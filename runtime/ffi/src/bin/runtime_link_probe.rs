use std::ffi::CString;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(command) = args.next() else {
        eprintln!("usage: runtime_link_probe <print-i64|panic|panic-at|generator-panic> [arg]");
        std::process::exit(2);
    };

    match command.as_str() {
        "print-i64" => {
            let value = args
                .next()
                .expect("print-i64 requires one integer argument")
                .parse::<i64>()
                .expect("print-i64 argument must be a valid i64");
            reml_runtime_ffi::print_i64_debug(value);
        }
        "panic" => {
            let message = args.next().expect("panic requires one message argument");
            let c_string = CString::new(message).expect("panic message must not contain NUL");
            reml_runtime_ffi::runtime_panic(c_string.as_c_str());
        }
        "panic-at" => {
            let message = args.next().expect("panic-at requires message argument");
            let file = args.next().expect("panic-at requires file argument");
            let line = args
                .next()
                .expect("panic-at requires line argument")
                .parse::<i32>()
                .expect("panic-at line must be a valid i32");
            let c_message = CString::new(message).expect("panic-at message must not contain NUL");
            let c_file = CString::new(file).expect("panic-at file must not contain NUL");
            reml_runtime_ffi::runtime_panic_at(c_message.as_c_str(), c_file.as_c_str(), line);
        }
        "generator-panic" => {
            let generator = reml_runtime_ffi::generator_panic_ptr();
            let _ = reml_runtime_ffi::generator_next_value(&generator);
        }
        other => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
}
