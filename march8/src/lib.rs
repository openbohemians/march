//! March8: March's compiler in Rust (docs/MACHINE.md). The symbolic stack
//! machine, `stage`, runs March on judgments and leaves code
//! for the machine, `machine`, which runs it. System March, in march7, is
//! frozen; March will compile itself again once it is mature.
pub mod code;
pub mod error;
pub mod image;
pub mod machine;
pub mod prims;
pub mod read;
pub mod record;
pub mod serve;
pub mod show;
pub mod stage;
pub mod store;
pub mod symbols;
pub mod types;

pub use code::{Blob, Cid, Op, Primitive};
pub use error::{Error, Kind, Level, Pos, Warning};
pub use image::Image;
pub use machine::{Machine, Stats};

use stage::Stage;
use symbols::Symbols;
use types::Type;

/// The core vocabulary, in March.
pub const CORE: &str = include_str!("../core/core.march");

/// A machine, a stage and the types of the values on the machine's stack.
/// Each piece of source given to it is compiled as a word that takes the
/// stack as its inputs, then run.
pub struct Session {
    pub machine: Machine,
    pub stage: Stage,
    symbols: Symbols,
    /// The types of the values on the machine's stack, the deepest first.
    pub types: Vec<Type>,
    /// Steps a piece of source may run for.
    pub fuel: u64,
    /// Whether source is Symbolic Forth, the lowest form, rather than the
    /// intermediate form (doc/design/TYPES.md 2.2).
    pub symbolic: bool,
}

impl Default for Session {
    fn default() -> Self {
        Self::new()
    }
}

impl Session {
    /// A session with the core vocabulary.
    pub fn new() -> Self {
        let mut s = Self::bare();
        s.stage.core = true;
        s.eval(CORE).expect("the core vocabulary compiles");
        s.stage.core = false;
        s
    }

    /// A session with the core, and each clause the core defines as its
    /// check found it, for the views: what `march8 serve` shows of the
    /// core.
    pub fn core_viewed() -> (Self, Vec<stage::View>) {
        let mut s = Self::bare();
        s.stage.core = true;
        s.stage.views = Some(Vec::new());
        s.eval(CORE).expect("the core vocabulary compiles");
        s.stage.core = false;
        let views = s.stage.views.take().unwrap_or_default();
        (s, views)
    }

    /// A session with the primitives only.
    pub fn bare() -> Self {
        Self {
            machine: Machine::empty(),
            stage: Stage::new(),
            symbols: Symbols::standard(),
            types: Vec::new(),
            fuel: 10_000_000,
            symbolic: false,
        }
    }

    /// Compiles source as a word taking the stack, without running it: its
    /// code, and the types of the stack after it. The code and data it made,
    /// the instances it compiled among them, are published even if it fails,
    /// since the stage keeps the instances.
    pub fn compile(&mut self, src: &str) -> error::Result<(Vec<Op>, Vec<Type>)> {
        let r = self.compile_word(src);
        for blob in std::mem::take(&mut self.stage.blobs) {
            if let Err(e) = self.machine.publish(blob) {
                self.stage.forget_instances();
                return Err(e.into());
            }
        }
        r
    }

    fn compile_word(&mut self, src: &str) -> error::Result<(Vec<Op>, Vec<Type>)> {
        let toks = if self.symbolic {
            read::read_symbolic(src, &self.symbols)?
        } else {
            let (toks, labels) = read::read_labeled(src, &self.symbols)?;
            self.stage.labeled = labels;
            toks
        };
        self.stage.begin(&self.types);
        self.stage.run_source(&toks)?;
        let types = self.stage.finish()?;
        let code = std::mem::take(&mut self.stage.code);
        Ok((self.stage.seal(code).0, types))
    }

    /// Compiles source and runs it.
    pub fn eval(&mut self, src: &str) -> error::Result<()> {
        let (ops, types) = self.compile(src)?;
        // The stack as it was is held too, to be put back if the run fails;
        // what a failed run leaves is not freed.
        let before = self.machine.stack.clone();
        let counted: Vec<u64> = before
            .iter()
            .zip(&self.types)
            .filter(|&(_, &t)| self.stage.types.counted(t))
            .map(|(&c, _)| c)
            .collect();
        let xt = self.machine.define(&ops)?;
        self.machine.hold_all(&counted)?;
        if let Err(e) = self.machine.run(xt, self.fuel) {
            self.machine.stack = before;
            return Err(e.into());
        }
        self.machine.release_all(&counted)?;
        assert_eq!(
            self.machine.stack.len(),
            types.len(),
            "the stage's judgments match the machine's stack"
        );
        self.types = types;
        Ok(())
    }

    /// Compiles source, without running it, and shows each clause it
    /// defines with the types on the stack after each step of its body,
    /// found as the clause is checked (doc/design/VIEWS.md 4). Of a source
    /// that fails, what it shows stops where it failed.
    pub fn view(&mut self, src: &str) -> (String, error::Result<()>) {
        let (views, r) = self.viewed(src);
        (show::views(&views, src, &self.stage.types), r)
    }

    /// Compiles source, without running it, and shows each word it defines
    /// as a table of its clauses, when each applies and what it does
    /// (doc/design/VIEWS.md 5).
    pub fn table(&mut self, src: &str) -> (String, error::Result<()>) {
        let (views, r) = self.viewed(src);
        (show::tables(&views, src, &self.stage.types), r)
    }

    /// Compiles source, without running it, and gives each clause it
    /// defines as its check found it, for the views.
    pub fn viewed(&mut self, src: &str) -> (Vec<stage::View>, error::Result<()>) {
        self.stage.views = Some(Vec::new());
        let r = self.compile(src).map(|_| ());
        (self.stage.views.take().unwrap_or_default(), r)
    }

    /// The values on the stack, written by their types: `<2> 42 "abab"`.
    pub fn show(&self) -> String {
        let mut out = format!("<{}>", self.types.len());
        for (&v, &t) in self.machine.stack.iter().zip(&self.types) {
            out.push(' ');
            show::value(&self.machine, &self.stage.types, v, t, &mut out);
        }
        out
    }

    /// The values on the stack, each followed by its type in a bracket, so
    /// the line reads back as March: `<2> 42 < i64 > "abab" < string >`.
    pub fn show_typed(&self) -> String {
        let mut out = format!("<{}>", self.types.len());
        for (&v, &t) in self.machine.stack.iter().zip(&self.types) {
            out.push(' ');
            show::value(&self.machine, &self.stage.types, v, t, &mut out);
            out.push_str(&format!(" < {} >", self.stage.types.name(t)));
        }
        out
    }

    /// The warnings found since this was last asked.
    pub fn take_warnings(&mut self) -> Vec<Warning> {
        std::mem::take(&mut self.stage.warnings)
    }

    /// What the program has written since this was last asked, after what
    /// code run while compiling wrote, `[ … ] !`'s.
    pub fn take_output(&mut self) -> Vec<u8> {
        let mut out = std::mem::take(&mut self.stage.output);
        out.extend(self.machine.take_output());
        out
    }
}
