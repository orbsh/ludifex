use bevy::prelude::{App, FixedUpdate, IntoScheduleConfigs, Resource, SystemSet};

/// The kernel's tick chain inside [`FixedUpdate`]. A module's rule systems emit
/// commands in [`LudifexSet::Emit`]; the kernel alone applies them in
/// [`LudifexSet::Apply`] and publishes the new snapshot in [`LudifexSet::Publish`].
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LudifexSet {
    /// Modules read the last published snapshot and emit commands.
    Emit,
    /// The kernel drains `CommandOut`, runs authority checks and mutates the world.
    Apply,
    /// The kernel writes the new snapshot for modules and presentation to read.
    Publish,
}

/// Chain the three kernel sets in order inside `FixedUpdate`. The kernel plugin calls
/// this once before modules are installed; modules only place systems in the sets.
pub fn configure_kernel_schedule(app: &mut App) {
    app.configure_sets(
        FixedUpdate,
        (LudifexSet::Emit, LudifexSet::Apply, LudifexSet::Publish).chain(),
    );
}

/// The command outbox. Modules emit into it; only the kernel's `Apply` system drains
/// it. This is the single mutation input of the world authority (ADR-0001).
#[derive(Resource)]
pub struct CommandOut<C> {
    pending: Vec<C>,
}

impl<C: Send + Sync + 'static> Default for CommandOut<C> {
    fn default() -> Self {
        Self {
            pending: Vec::new(),
        }
    }
}

impl<C: Send + Sync + 'static> CommandOut<C> {
    pub fn emit(&mut self, command: C) {
        self.pending.push(command);
    }

    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Drain the outbox. Only the kernel's `Apply` system calls this.
    pub fn take(&mut self) -> Vec<C> {
        std::mem::take(&mut self.pending)
    }
}

/// The last published snapshot of kernel state. Modules and presentation read it;
/// only the kernel's `Publish` system replaces it.
#[derive(Resource)]
pub struct Snapshot<S> {
    state: S,
}

impl<S: Send + Sync + 'static> Snapshot<S> {
    pub fn new(state: S) -> Self {
        Self { state }
    }

    pub fn get(&self) -> &S {
        &self.state
    }

    /// Replace the published state. Only the kernel's `Publish` system calls this.
    pub fn publish(&mut self, state: S) {
        self.state = state;
    }
}
