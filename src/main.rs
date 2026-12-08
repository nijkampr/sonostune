fn main() {
    // a closed output pipe (`| head -1`) ends it quietly instead of with a panic message
    sonostune::ui::pipe::quietly(sonostune::ui::cli::main);
}
