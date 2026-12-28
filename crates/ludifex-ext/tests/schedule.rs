use bevy::prelude::{App, FixedUpdate, IntoScheduleConfigs, Plugin, Res, ResMut, Resource, Update};
use ludifex_ext::{
    CommandOut, LudifexSet, Module, ModuleId, ModuleManifest, ModuleRegistry, ModuleSet, Snapshot,
    Tick, configure_kernel_schedule,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TestCommand {
    Inc,
}

#[derive(Resource, Default)]
struct KernelState {
    counter: u32,
}

#[derive(Resource, Default)]
struct ModuleLog(Vec<&'static str>);

#[derive(Resource, Default)]
struct SeenSnapshots(Vec<u32>);

struct StubKernel;

impl Plugin for StubKernel {
    fn build(&self, app: &mut App) {
        configure_kernel_schedule(app);
        app.insert_resource(KernelState::default())
            .insert_resource(CommandOut::<TestCommand>::default())
            .insert_resource(Snapshot::new(0u32))
            .add_systems(FixedUpdate, apply_commands.in_set(LudifexSet::Apply))
            .add_systems(FixedUpdate, publish_state.in_set(LudifexSet::Publish));
    }
}

fn apply_commands(mut out: ResMut<CommandOut<TestCommand>>, mut state: ResMut<KernelState>) {
    for command in out.take() {
        match command {
            TestCommand::Inc => state.counter += 1,
        }
    }
}

fn publish_state(state: Res<KernelState>, tick: Res<Tick>, mut snapshot: ResMut<Snapshot<u32>>) {
    snapshot.publish(state.counter, *tick);
}

struct EmitterModule;

impl Module for EmitterModule {
    fn manifest(&self) -> ModuleManifest {
        ModuleManifest::new("emitter", "0.1.0")
    }

    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, emit_one.in_set(LudifexSet::Emit))
            .add_systems(Update, record_snapshot);
    }
}

fn emit_one(mut out: ResMut<CommandOut<TestCommand>>) {
    out.emit(TestCommand::Inc);
}

fn record_snapshot(
    snapshot: Res<Snapshot<u32>>,
    mut log: ResMut<ModuleLog>,
    mut seen: ResMut<SeenSnapshots>,
) {
    log.0.push("module-read");
    seen.0.push(*snapshot.get());
}

struct IdleModule;

impl Module for IdleModule {
    fn manifest(&self) -> ModuleManifest {
        ModuleManifest::new("idle", "0.1.0")
    }

    fn build(&self, app: &mut App) {
        app.add_systems(FixedUpdate, mark_emit.in_set(LudifexSet::Emit))
            .add_systems(FixedUpdate, mark_apply.in_set(LudifexSet::Apply))
            .add_systems(FixedUpdate, mark_publish.in_set(LudifexSet::Publish));
    }
}

fn mark_emit(mut log: ResMut<ModuleLog>) {
    log.0.push("emit");
}

fn mark_apply(mut log: ResMut<ModuleLog>) {
    log.0.push("apply");
}

fn mark_publish(mut log: ResMut<ModuleLog>) {
    log.0.push("publish");
}

fn app_with_modules(modules: impl IntoIterator<Item = ModuleId>) -> App {
    let mut app = App::new();
    app.insert_resource(ModuleLog::default());
    app.insert_resource(SeenSnapshots::default());
    app.add_plugins(StubKernel);

    let mut registry = ModuleRegistry::new();
    registry.register(EmitterModule).unwrap();
    registry.register(IdleModule).unwrap();
    registry.apply(&mut app, &ModuleSet::new(modules)).unwrap();
    app
}

/// One fixed tick, then one frame: the kernel chain runs in `FixedUpdate`, module
/// and presentation readers run in `Update` against the published snapshot.
fn tick(app: &mut App) {
    app.world_mut().run_schedule(FixedUpdate);
    if app.get_schedule(Update).is_some() {
        app.world_mut().run_schedule(Update);
    }
}

#[test]
fn a_module_command_is_applied_and_published_within_the_tick() {
    let mut app = app_with_modules([ModuleId::new("emitter")]);

    tick(&mut app);

    let state = app.world().resource::<KernelState>();
    let snapshot = app.world().resource::<Snapshot<u32>>();
    assert_eq!(state.counter, 1);
    assert_eq!(*snapshot.get(), 1);
}

#[test]
fn the_kernel_sets_run_emit_then_apply_then_publish() {
    let mut app = app_with_modules([ModuleId::new("idle")]);

    tick(&mut app);

    assert_eq!(
        app.world().resource::<ModuleLog>().0,
        ["emit", "apply", "publish"]
    );
}

#[test]
fn a_module_reads_the_snapshot_published_by_the_tick() {
    let mut app = app_with_modules([ModuleId::new("emitter")]);

    tick(&mut app);
    tick(&mut app);

    assert_eq!(app.world().resource::<SeenSnapshots>().0, [1, 2]);
}

#[test]
fn the_tick_counter_advances_once_per_kernel_chain_run() {
    let mut app = app_with_modules([ModuleId::new("emitter")]);

    assert_eq!(app.world().resource::<Tick>().0, 0);
    tick(&mut app);
    assert_eq!(app.world().resource::<Tick>().0, 1);
    assert_eq!(app.world().resource::<Snapshot<u32>>().tick(), 1);
    tick(&mut app);
    assert_eq!(app.world().resource::<Tick>().0, 2);
    assert_eq!(app.world().resource::<Snapshot<u32>>().tick(), 2);
    assert_eq!(*app.world().resource::<Snapshot<u32>>().get(), 2);
}
