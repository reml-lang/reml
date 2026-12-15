//! Selects whitespace and layout handling and applies it in a temporary scope.
use super::{
    decode_layout_profile, decode_lex_space, AutoWhitespaceConfig, AutoWhitespaceStrategy,
    LayoutProfile, ParseState, Parser, Reply, RunConfig,
};

pub(super) fn parser<T>(parser: Parser<T>, cfg: AutoWhitespaceConfig) -> Parser<T>
where
    T: Clone + Send + Sync + 'static,
{
    // Capture configuration fields and the child in their original first-use order without cloning the entire configuration.
    Parser::new(move |state| execute(state, cfg.strategy, &cfg.profile, &cfg.layout, &parser))
}

/// Retains the previous, chosen, and run profiles in the caller scope. Panic handling follows the original restoration behavior.
#[inline(always)]
fn execute<T>(
    state: &mut ParseState,
    strategy: AutoWhitespaceStrategy,
    profile: &Option<Parser<()>>,
    layout: &Option<LayoutProfile>,
    parser: &Parser<T>,
) -> Reply<T>
where
    T: Clone + Send + Sync + 'static,
{
    let chosen_space = choose_space(&state.run_config, strategy, profile);
    let prev_space = state.space();
    let applied_space = chosen_space.clone().or_else(|| prev_space.clone());
    if let Some(sp) = applied_space {
        state.set_space(Some(sp));
    } else {
        state.set_space(None);
    }
    // Keep the String owners in run_layout alive until the callback returns, in their original order.
    let run_layout = read_layout(&state.run_config, strategy);
    let chosen_layout = choose_layout(&run_layout, strategy, layout);
    let prev_layout = state.layout_profile();
    let applied_layout = chosen_layout.clone().or_else(|| prev_layout.clone());
    state.set_layout_profile(applied_layout);
    let reply = parser.parse(state);
    state.set_space(prev_space);
    state.set_layout_profile(prev_layout);
    reply
}

#[inline(always)]
fn choose_space(
    run_config: &RunConfig,
    strategy: AutoWhitespaceStrategy,
    profile: &Option<Parser<()>>,
) -> Option<Parser<()>> {
    let run_space = match strategy {
        AutoWhitespaceStrategy::ForceProfile | AutoWhitespaceStrategy::NoLexBridge => None,
        _ => decode_lex_space(run_config),
    };
    match strategy {
        AutoWhitespaceStrategy::PreferRunConfig => run_space.or_else(|| profile.clone()),
        AutoWhitespaceStrategy::ForceProfile => profile.clone(),
        AutoWhitespaceStrategy::NoLexBridge => None,
    }
}

#[inline(always)]
fn read_layout(run_config: &RunConfig, strategy: AutoWhitespaceStrategy) -> Option<LayoutProfile> {
    match strategy {
        AutoWhitespaceStrategy::ForceProfile | AutoWhitespaceStrategy::NoLexBridge => None,
        _ => decode_layout_profile(run_config),
    }
}

/// Selects the profile by priority, preserving String clone order and ownership of run_layout.
#[inline(always)]
fn choose_layout(
    run_layout: &Option<LayoutProfile>,
    strategy: AutoWhitespaceStrategy,
    layout: &Option<LayoutProfile>,
) -> Option<LayoutProfile> {
    match strategy {
        AutoWhitespaceStrategy::PreferRunConfig => run_layout.clone().or_else(|| layout.clone()),
        AutoWhitespaceStrategy::ForceProfile => layout.clone(),
        AutoWhitespaceStrategy::NoLexBridge => None,
    }
}

#[cfg(test)]
mod tests;
