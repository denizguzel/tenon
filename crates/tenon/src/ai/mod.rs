//! AI commit messages without GPUI: the settings, the checks a request passes before
//! anything leaves the machine, building the provider, streaming text into the commit box
//! and what the "What was sent" view lists. The window (`ui::ai`,
//! `ui::local_changes::ai`, `ui::preferences::ai`) only draws them.

mod providers;
mod report;
mod session;
mod settings;

pub(crate) use providers::{build_provider, openai_key};
pub(crate) use report::{
    DiffFile, DiffLine, DiffLineKind, LeftOutKind, Outcome, OutcomeMark, SectionId, SentSection,
    cost_text, diff_files, facts, footer_text, left_out_lines, masked_excerpt, masked_lines,
    outcomes, overview, request_plain_text, sent_sections,
};
pub(crate) use session::{RunSummary, follow_up_base, split_streamed};
pub(crate) use settings::{AiSettings, Blocked, ProviderChoice, host_of, is_local, preset_name};
