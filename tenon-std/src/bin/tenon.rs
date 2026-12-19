#![forbid(unsafe_code)]

fn main() -> std::process::ExitCode {
    tenon_lang::shell::main(vec![tenon_std::library(), tenon_std::sys::library()], &tenon_lang::shell::args())
}
