use std::path::Path;

pub struct Pcre2Version {
    pub library: String,
    pub unicode: Option<String>,
}

pub fn read(program: &Path, args: &[String], stage: &str) -> Result<Pcre2Version, String> {
    let output = run(program, args, stage)?;
    let text =
        String::from_utf8(output).map_err(|_| format!("{stage}の結果がUTF-8ではありません"))?;
    let mut lines = text.lines();
    let library = lines
        .next()
        .filter(|line| !line.is_empty())
        .ok_or_else(|| format!("{stage}の結果にPCRE2の版がありません"))?;
    let unicode = lines
        .next()
        .ok_or_else(|| format!("{stage}の結果にUnicodeの版情報がありません"))?;
    if lines.next().is_some() {
        return Err(format!("{stage}から予期しない結果を受け取りました"));
    }
    Ok(Pcre2Version {
        library: library.into(),
        unicode: (!unicode.is_empty()).then(|| unicode.into()),
    })
}

pub(crate) fn run(program: &Path, args: &[String], stage: &str) -> Result<Vec<u8>, String> {
    let output = crate::command_output(program, args, None, Some(10_000), true)
        .map_err(|error| format!("{stage}を起動できません ({})。{error}", program.display()))?;
    if output.timed_out {
        return Err(format!("{stage}がタイムアウトしました"));
    }
    if !output.status.success() {
        return Err(format!(
            "{stage}に失敗しました ({})。{}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    Ok(output.stdout)
}
