//! Borrow words for bash/zsh; fish consumes the original borrowed-item Vec before words drop.
pub(super) fn words(shell: &str, words: &str) {
    match shell {
        "bash" => println!("complete -W '{words}' reml"),
        "zsh" => println!("compctl -k '({words})' reml"),
        _ => unreachable!(),
    }
}

pub(super) fn fish(commands: Vec<&str>) {
    for command in commands {
        println!("complete -c reml -f -a '{command}'");
    }
}
