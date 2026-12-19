//! sl-mcp: the bridge between an AI (Claude Code, Claude Desktop) and a
//! running softlight. The `sl-mcp` program speaks the Model Context
//! Protocol with the AI on its standard input and output (`main.rs`), and
//! passes each tool call to softlight through a local door (`door.rs`),
//! in the words of `protocol.rs`. softlight's side of the door is
//! `apps/softlight/src/ai_bridge`; this library is shared by both.

pub mod door;
pub mod protocol;
