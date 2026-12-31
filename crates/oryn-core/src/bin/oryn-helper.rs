fn main() {
    let served = oryn_core::helper::serve(std::env::args_os().skip(1));
    std::process::exit(served.unwrap_or(1));
}
