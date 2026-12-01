//! Interactive front end. **Owner: Rahik (P4.12c).** A thin loop over the
//! same engine as batch mode: read a line, [`crate::script::parse_command`],
//! [`crate::engine::Engine::execute`], print with [`crate::transcript::render`].
//! Errors print and continue instead of aborting.

use crate::engine::Engine;
use crate::error::Result;
use crate::process::Launcher;

pub fn run<L: Launcher>(engine: &mut Engine<L>) -> Result<()> {
    todo!("P4.12c: prompt loop")
}
