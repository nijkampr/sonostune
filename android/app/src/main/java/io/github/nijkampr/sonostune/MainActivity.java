package io.github.nijkampr.sonostune;

import com.google.androidgamesdk.GameActivity;

/** The window. All the work happens in the Rust library named in the manifest. */
public class MainActivity extends GameActivity {
    static {
        System.loadLibrary("sonostune_android");
    }
}
