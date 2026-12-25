//! What a login item holds: the text that makes each system start a sonostune job when a person signs in. There are two jobs,
//! the background service (`sonostune service run`) and the small remote (`sonostune tray --at-sign-in`), each with names of its
//! own so that one never finds, changes or removes the other's item. Pure text, so it is the same on every system and a test
//! can read it. Nothing here touches a disk or a program.

/// What one login item starts, and how each system names and keeps it.
#[derive(Debug, PartialEq, Eq)]
pub struct Job {
    /// The name of the login item on a Mac (the same kind of id as the app's).
    pub label: &'static str,
    /// How Linux starts it.
    pub linux: Linux,
    /// The name of the task on Windows.
    pub task: &'static str,
    /// The words after the program that start the job.
    pub args: [&'static str; 2],
    /// Does the system start it again after a crash? The service does. The icon does not: a fault must not make it start over and
    /// over, and an icon closed from its menu stays closed until the next sign-in.
    pub restarts: bool,
    /// How long the system waits for it to end by itself before it stops it the hard way, in seconds (a Mac and a systemd unit).
    pub stop: u32,
    /// Is it a program with an icon on the screen? A Mac then runs it as an interactive program of the person's desktop session.
    pub interactive: bool,
    /// Does making the item start the job now, and does taking it away stop it? The service does. The icon does neither: it is only
    /// started at the next sign-in, and a running icon is left alone when the item goes.
    pub now: bool,
    /// The command that says how the item is, named in messages.
    pub status: &'static str,
}

/// How Linux starts a job at sign-in.
#[derive(Debug, PartialEq, Eq)]
pub enum Linux {
    /// A systemd user service, started now and kept running: for a program with no screen.
    Unit { name: &'static str, description: &'static str },
    /// An autostart entry of the desktop (a `.desktop` file in `autostart`): for a program with an icon, which needs the desktop's
    /// own environment (the display), and which must not be a child of a unit, because the system ends a unit's whole group with it.
    Autostart { file: &'static str, name: &'static str, name_nl: &'static str, comment: &'static str, comment_nl: &'static str },
}

/// The background service.
pub const SERVICE: Job = Job {
    label: "io.github.nijkampr.sonostune.service",
    linux: Linux::Unit { name: "sonostune.service", description: "sonostune: rules, volume ceilings and soft alarms for your speakers" },
    task: "sonostune",
    args: ["service", "run"],
    restarts: true,
    stop: STOP_SECONDS,
    interactive: false,
    now: true,
    status: "sonostune service status",
};

/// The small remote in the menu bar and the tray.
pub const TRAY: Job = Job {
    label: "io.github.nijkampr.sonostune.tray",
    linux: Linux::Autostart {
        file: "sonostune-tray.desktop",
        name: "sonostune small remote",
        name_nl: "sonostune kleine afstandsbediening",
        comment: "A small icon with what plays and the volume",
        comment_nl: "Een klein icoon met wat er speelt en het volume",
    },
    task: "sonostune-tray",
    args: ["tray", "--at-sign-in"],
    restarts: false,
    stop: 20,
    interactive: true,
    now: false,
    status: "sonostune tray login",
};

/// How long the system waits for the service to end by itself before it stops it the hard way. The service puts the
/// sound back in every room first, which can take a while when a speaker does not answer: this is more than that wait.
pub const STOP_SECONDS: u32 = 60;

/// Text that is safe between XML tags and inside XML quotes.
pub fn xml_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// The Mac's LaunchAgent: starts at sign-in. A job that `restarts` starts again after a crash (not after a clean end, so
/// `service remove` and a person's Ctrl-C stay ended). It keeps no log file: nothing is left behind, and no notice can end up in one.
pub fn mac_plist(job: &Job, exe: &str) -> String {
    let keep = if job.restarts {
        "<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>\n<key>ThrottleInterval</key><integer>30</integer>\n"
    } else {
        ""
    };
    // an icon belongs to the person's desktop session; the service has no screen and runs at a low priority
    let kind = if job.interactive {
        "<key>ProcessType</key><string>Interactive</string>\n<key>LimitLoadToSessionType</key><string>Aqua</string>\n"
    } else {
        "<key>ProcessType</key><string>Background</string>\n"
    };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
<plist version=\"1.0\">\n\
<dict>\n\
  <key>Label</key><string>{label}</string>\n\
  <key>ProgramArguments</key>\n\
  <array>\n\
    <string>{exe}</string>\n\
    <string>{a}</string>\n\
    <string>{b}</string>\n\
  </array>\n\
  <key>RunAtLoad</key><true/>\n\
{keep}\
  <key>ExitTimeOut</key><integer>{stop}</integer>\n\
{kind}\
  <key>StandardOutPath</key><string>/dev/null</string>\n\
  <key>StandardErrorPath</key><string>/dev/null</string>\n\
</dict>\n\
</plist>\n",
        label = xml_escape(job.label),
        stop = job.stop,
        exe = xml_escape(exe),
        a = xml_escape(job.args[0]),
        b = xml_escape(job.args[1]),
        keep = keep,
        kind = kind
    )
}

/// Text read back from XML: the five names that `xml_escape` writes, and numbers like `&#39;` (a system may write a quote its own way).
pub fn xml_unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        let Some(end) = tail.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &tail[1..];
            continue;
        };
        let name = &tail[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name.strip_prefix('#').and_then(|n| match n.strip_prefix(['x', 'X']) {
                Some(hex) => u32::from_str_radix(hex, 16).ok(),
                None => n.parse().ok(),
            }).and_then(char::from_u32),
        };
        match ch {
            Some(c) => out.push(c),
            None => out.push_str(&tail[..=end]),
        }
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    out
}

/// What program a task's XML starts: the text of its `Command` tag, read back. None when there is none.
pub fn task_command(xml: &str) -> Option<String> {
    let start = xml.find("<Command>")? + "<Command>".len();
    let end = xml[start..].find("</Command>")? + start;
    Some(xml_unescape(xml[start..end].trim()))
}

/// A path as one word in a systemd command line: in double quotes, with the characters systemd reads inside them
/// written out (a backslash, a quote, and a percent sign that would start a specifier).
pub fn systemd_word(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '%' => out.push_str("%%"),
            '$' => out.push_str("$$"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32 & 0xff)),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The Linux user service: starts with the person's session (`default.target` of the user manager), writes to no file of its own,
/// and restarts after a failure when the job `restarts`. Only for a job that is a `Linux::Unit`.
pub fn systemd_unit(job: &Job, exe: &str) -> String {
    let Linux::Unit { description, .. } = job.linux else { return String::new() };
    let restart = if job.restarts { "Restart=on-failure\nRestartSec=30\n" } else { "Restart=no\n" };
    format!(
        "[Unit]\n\
Description={description}\n\
\n\
[Service]\n\
Type=simple\n\
ExecStart={exe} {a} {b}\n\
{restart}\
TimeoutStopSec={stop}\n\
\n\
[Install]\n\
WantedBy=default.target\n",
        description = description,
        exe = systemd_word(exe),
        stop = job.stop,
        a = job.args[0],
        b = job.args[1],
        restart = restart
    )
}

/// A path as the program in the `Exec` of a desktop entry. The Desktop Entry Specification (the Exec key) wants a word with a
/// reserved character in double quotes, with the double quote, the backtick, the dollar sign and the backslash given one more
/// backslash; and a value of type string reads `\\` as one backslash, so each of those takes two backslashes in the file (a
/// backslash itself four). A percent sign starts a field code, and `%%` is a real one. A line break can't be in a path here.
pub fn desktop_word(path: &str) -> String {
    let mut out = String::from("\"");
    for c in path.chars() {
        match c {
            '\\' => out.push_str("\\\\\\\\"),
            '"' | '`' | '$' => {
                out.push_str("\\\\");
                out.push(c);
            }
            '%' => out.push_str("%%"),
            '\n' | '\r' => out.push(' '),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The line of a desktop entry that starts the job.
pub fn desktop_exec(job: &Job, exe: &str) -> String {
    format!("Exec={} {} {}", desktop_word(exe), job.args[0], job.args[1])
}

/// The Linux autostart entry (`~/.config/autostart/<file>`, the Autostart Specification): the desktop starts it with the
/// session, in its environment. No tool runs for it: it is a file. The desktop's own list of startup programs shows it and can
/// switch it off. Only for a job that is a `Linux::Autostart`.
pub fn desktop_entry(job: &Job, exe: &str) -> String {
    let Linux::Autostart { name, name_nl, comment, comment_nl, .. } = job.linux else { return String::new() };
    format!(
        "[Desktop Entry]\n\
Type=Application\n\
Name={name}\n\
Name[nl]={name_nl}\n\
Comment={comment}\n\
Comment[nl]={comment_nl}\n\
{exec}\n\
Terminal=false\n",
        exec = desktop_exec(job, exe)
    )
}

/// What a Windows command line needs around a path: in double quotes (a path can't hold a double quote).
pub fn windows_word(path: &str) -> String {
    format!("\"{path}\"")
}

/// The Windows task, as the XML that `schtasks /Create /XML` reads: one trigger, when this person signs in; it runs as
/// this person with the least rights (no admin), is not stopped on battery, has no time limit and starts again after a
/// failure when the job `restarts`. `user` is `DOMAIN\\name`.
pub fn windows_task_xml(job: &Job, exe: &str, user: &str) -> String {
    let restart = if job.restarts { "<RestartOnFailure><Interval>PT1M</Interval><Count>999</Count></RestartOnFailure>\n" } else { "" };
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-16\"?>\n\
<Task version=\"1.2\" xmlns=\"http://schemas.microsoft.com/windows/2004/02/mit/task\">\n\
  <Triggers>\n\
    <LogonTrigger>\n\
      <Enabled>true</Enabled>\n\
      <UserId>{user}</UserId>\n\
    </LogonTrigger>\n\
  </Triggers>\n\
  <Principals>\n\
    <Principal id=\"Author\">\n\
      <UserId>{user}</UserId>\n\
      <LogonType>InteractiveToken</LogonType>\n\
      <RunLevel>LeastPrivilege</RunLevel>\n\
    </Principal>\n\
  </Principals>\n\
  <Settings>\n\
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>\n\
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>\n\
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>\n\
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>\n\
    <StartWhenAvailable>true</StartWhenAvailable>\n\
    <Hidden>true</Hidden>\n\
{restart}\
  </Settings>\n\
  <Actions Context=\"Author\">\n\
    <Exec>\n\
      <Command>{exe}</Command>\n\
      <Arguments>{a} {b}</Arguments>\n\
    </Exec>\n\
  </Actions>\n\
</Task>\n",
        user = xml_escape(user),
        exe = xml_escape(exe),
        a = xml_escape(job.args[0]),
        b = xml_escape(job.args[1]),
        restart = restart
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mac_file_starts_the_program_with_the_service_words_and_escapes_the_path() {
        let text = mac_plist(&SERVICE, "/Apps/Sono & Co/<sonostune>");
        assert!(text.contains("<string>/Apps/Sono &amp; Co/&lt;sonostune&gt;</string>"), "{text}");
        assert!(text.contains("<string>service</string>\n<string>run</string>"), "{text}");
        assert!(text.contains("<key>RunAtLoad</key><true/>"), "{text}");
        // a clean end stays ended
        assert!(text.contains("<key>SuccessfulExit</key><false/>"), "{text}");
        assert!(text.contains(SERVICE.label));
    }

    #[test]
    fn the_linux_unit_quotes_the_path() {
        let text = systemd_unit(&SERVICE, "/home/a b/50%/sono\"tune");
        assert!(text.contains("ExecStart=\"/home/a b/50%%/sono\\\"tune\" service run\n"), "{text}");
        assert!(text.contains("WantedBy=default.target"), "{text}");
        assert_eq!(systemd_word("/x/$y\\z"), "\"/x/$$y\\\\z\"");
    }

    #[test]
    fn the_windows_task_runs_as_the_person_without_admin_rights() {
        let text = windows_task_xml(&SERVICE, "C:\\Program Files\\sono&tune\\sonostune.exe", "PC\\rene");
        assert!(text.contains("<RunLevel>LeastPrivilege</RunLevel>"), "{text}");
        assert!(text.contains("<LogonTrigger>") && text.contains("<UserId>PC\\rene</UserId>"), "{text}");
        assert!(text.contains("<Command>C:\\Program Files\\sono&amp;tune\\sonostune.exe</Command>"), "{text}");
        assert!(text.contains("<Arguments>service run</Arguments>"), "{text}");
        assert_eq!(windows_word("C:\\a b\\c.exe"), "\"C:\\a b\\c.exe\"");
    }

    #[test]
    fn a_path_with_a_line_break_cannot_start_a_new_line_in_the_unit() {
        let text = systemd_unit(&SERVICE, "/x/a\nExecStart=/bin/evil\tb");
        assert_eq!(text.lines().filter(|l| l.starts_with("ExecStart=")).count(), 1, "{text}");
        assert!(text.contains("\\n") && !text.contains("network-online"), "{text}");
    }

    #[test]
    fn the_stop_time_is_in_both_files() {
        assert!(mac_plist(&SERVICE, "/x").contains("<key>ExitTimeOut</key><integer>60</integer>"));
        assert!(systemd_unit(&SERVICE, "/x").contains("TimeoutStopSec=60\n"));
    }

    #[test]
    fn the_program_of_a_task_is_read_back_whatever_the_quotes() {
        let path = "C:\\Users\\Zoë\\O'Neil & Co\\sonostune.exe";
        let xml = windows_task_xml(&SERVICE, path, "PC\\zoe");
        assert_eq!(task_command(&xml).as_deref(), Some(path));
        // a system that writes the quote as a number, and the letter as a number
        let other = "<Task><Command>C:\\Users\\Zo&#235;\\O&#39;Neil &amp; Co\\sonostune.exe</Command></Task>";
        assert_eq!(task_command(other).as_deref(), Some(path));
        assert_eq!(task_command("<Task></Task>"), None);
        assert_eq!(xml_unescape("a &bogus; b & c &#xZZ;"), "a &bogus; b & c &#xZZ;");
    }

    #[test]
    fn xml_text_cannot_break_out() {
        assert_eq!(xml_escape("a&b<c>\"d'"), "a&amp;b&lt;c&gt;&quot;d&apos;");
    }

    #[test]
    fn the_two_jobs_never_share_a_name() {
        assert_ne!(SERVICE.label, TRAY.label);
        assert_ne!(SERVICE.linux, TRAY.linux);
        assert_ne!(SERVICE.task, TRAY.task);
        assert_ne!(SERVICE.args, TRAY.args);
        // a name is not the start of the other's, so no search by prefix finds both
        assert!(!TRAY.label.starts_with(SERVICE.label) && !SERVICE.label.starts_with(TRAY.label));
    }

    #[test]
    fn the_service_starts_again_after_a_crash_and_the_icon_never_does() {
        let (service, tray) = (mac_plist(&SERVICE, "/x"), mac_plist(&TRAY, "/x"));
        assert!(service.contains("<key>KeepAlive</key>") && service.contains("<key>ThrottleInterval</key>"));
        assert!(!tray.contains("KeepAlive") && !tray.contains("ThrottleInterval"), "{tray}");
        assert!(tray.contains("<key>RunAtLoad</key><true/>"));
        assert!(systemd_unit(&SERVICE, "/x").contains("Restart=on-failure\n"));
        assert!(windows_task_xml(&SERVICE, "C:\\x.exe", "PC\\a").contains("<RestartOnFailure>"));
        assert!(!windows_task_xml(&TRAY, "C:\\x.exe", "PC\\a").contains("Restart"));
    }

    #[test]
    fn the_icon_starts_with_its_own_words_and_the_files_carry_its_own_names() {
        let plist = mac_plist(&TRAY, "/Apps/sonostune");
        assert!(plist.contains("<string>tray</string>\n<string>--at-sign-in</string>"), "{plist}");
        assert!(plist.contains("<key>Label</key><string>io.github.nijkampr.sonostune.tray</string>"), "{plist}");
        assert!(plist.contains("<string>Interactive</string>") && plist.contains("<string>Aqua</string>"), "{plist}");
        assert!(!plist.contains("service"), "{plist}");
        assert!(desktop_entry(&TRAY, "/x").contains("Exec=\"/x\" tray --at-sign-in\n"));
        assert!(windows_task_xml(&TRAY, "C:\\x.exe", "PC\\a").contains("<Arguments>tray --at-sign-in</Arguments>"));
        // the service keeps its own words and a screenless process type
        assert!(mac_plist(&SERVICE, "/x").contains("<string>Background</string>") && !mac_plist(&SERVICE, "/x").contains("Aqua"));
    }

    /// What `beaf58d3` (before the icon had a login item) made for the service, for the path
    /// `/Applications/My "sonostune"/%a$b\c.app/Contents/MacOS/sonostune` and the user `PC\me & co`: the plist, the unit and the task.
    #[test]
    fn the_service_files_are_byte_for_byte_what_they_were() {
        let exe = "/Applications/My \"sonostune\"/%a$b\\c.app/Contents/MacOS/sonostune";
        let now = format!("=====PLIST\n{}=====UNIT\n{}=====TASK\n{}=====END\n", mac_plist(&SERVICE, exe), systemd_unit(&SERVICE, exe), windows_task_xml(&SERVICE, exe, "PC\\me & co"));
        assert_eq!(now, include_str!("service_main.golden.txt"));
    }

    #[test]
    fn a_path_is_quoted_for_the_desktop_the_way_the_specification_says() {
        assert_eq!(desktop_word("/opt/sonostune"), "\"/opt/sonostune\"");
        assert_eq!(desktop_word("/opt/my app/sonostune"), "\"/opt/my app/sonostune\"");
        // a double quote, a backtick and a dollar sign take two backslashes in the file, a backslash four, a percent sign doubles
        assert_eq!(desktop_word("/a\"b`c$d"), "\"/a\\\\\"b\\\\`c\\\\$d\"");
        assert_eq!(desktop_word("C:\\x"), "\"C:\\\\\\\\x\"");
        assert_eq!(desktop_word("/50%/x"), "\"/50%%/x\"");
        // a single quote is fine inside double quotes
        assert_eq!(desktop_word("/it's"), "\"/it's\"");
    }

    #[test]
    fn a_path_with_a_line_break_cannot_start_a_new_line_in_the_entry() {
        let text = desktop_entry(&TRAY, "/x/a\nExec=/bin/evil\rb");
        assert_eq!(text.lines().filter(|l| l.starts_with("Exec=")).count(), 1, "{text}");
    }

    #[test]
    fn the_icons_autostart_entry_is_a_plain_application_with_no_terminal() {
        let text = desktop_entry(&TRAY, "/Apps/sono tune");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "[Desktop Entry]");
        for line in ["Type=Application", "Terminal=false", "Name=sonostune small remote", "Exec=\"/Apps/sono tune\" tray --at-sign-in"] {
            assert!(lines.contains(&line), "{line}: {text}");
        }
        assert!(lines.iter().any(|l| l.starts_with("Name[nl]=") && l.len() > "Name[nl]=".len()), "{text}");
        assert!(lines.iter().any(|l| l.starts_with("Comment=")) && lines.iter().any(|l| l.starts_with("Comment[nl]=")), "{text}");
        // not switched off, and no other program's words
        assert!(!text.contains("Hidden") && !text.contains("Autostart-enabled") && !text.contains("service"), "{text}");
        assert!(!text.contains('\u{2013}') && !text.contains('\u{2014}'), "no dashes in what a person reads in the list of startup programs");
    }

    #[test]
    fn the_service_stays_a_unit_and_the_icon_an_autostart_entry() {
        assert!(matches!(SERVICE.linux, Linux::Unit { name: "sonostune.service", .. }));
        assert!(matches!(TRAY.linux, Linux::Autostart { file: "sonostune-tray.desktop", .. }));
        assert_eq!(systemd_unit(&TRAY, "/x"), "");
        assert_eq!(desktop_entry(&SERVICE, "/x"), "");
    }
}
