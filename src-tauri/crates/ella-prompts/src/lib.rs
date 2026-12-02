//! What Ella asks the cloud's model, as plain functions of what a talk or a
//! lesson has said so far.
//!
//! The desktop app builds its requests with these, and so does the prompt
//! playground (`supabase/functions/ella-playground`), compiled to
//! WebAssembly. One copy means a prompt a designer tries in the playground is
//! the app's, byte for byte, until they edit it. Nothing here may need a
//! file, a clock, a thread or the network, or it would not build for the
//! playground.

pub mod curriculum;
pub mod skill_forms;
pub mod domain;
pub mod topics;
pub mod lesson_prompt;
pub mod talk;
pub mod judges;
pub mod notes;
pub mod progress;
pub mod questions;
pub mod reply;
