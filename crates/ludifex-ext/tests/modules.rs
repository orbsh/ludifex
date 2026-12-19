use bevy::prelude::{App, Resource};
use ludifex_ext::{
    Module, ModuleId, ModuleManifest, ModuleRegistry, ModuleSet, RegistryError, ResolveError,
};

const COMBAT: ModuleId = ModuleId::new("combat");

#[derive(Resource, Default)]
struct InstallLog(Vec<&'static str>);

struct TestModule {
    manifest: ModuleManifest,
}

impl Module for TestModule {
    fn manifest(&self) -> ModuleManifest {
        self.manifest.clone()
    }

    fn build(&self, app: &mut App) {
        let id = self.manifest.id.as_str();
        if let Some(mut log) = app.world_mut().get_resource_mut::<InstallLog>() {
            log.0.push(id);
        }
    }
}

fn module(id: &'static str, requires: &'static [ModuleId]) -> TestModule {
    TestModule {
        manifest: ModuleManifest::new(id, "0.1.0").requiring(requires),
    }
}

fn registry() -> ModuleRegistry {
    let mut registry = ModuleRegistry::new();
    registry
        .register(module("combat", &[]))
        .unwrap()
        .register(module("vehicles", &[]))
        .unwrap()
        .register(module("element", &[COMBAT]))
        .unwrap();
    registry
}

fn app_with_log() -> App {
    let mut app = App::new();
    app.insert_resource(InstallLog::default());
    app
}

#[test]
fn a_selected_module_is_installed_and_an_unselected_one_is_not() {
    let registry = registry();
    let mut app = app_with_log();

    let resolved = registry
        .apply(&mut app, &ModuleSet::new([ModuleId::new("combat")]))
        .unwrap();

    assert_eq!(resolved.order(), [ModuleId::new("combat")]);
    assert_eq!(app.world().resource::<InstallLog>().0, ["combat"]);
}

#[test]
fn a_requirement_is_installed_before_the_module_that_needs_it() {
    let registry = registry();
    let mut app = app_with_log();

    let resolved = registry
        .apply(&mut app, &ModuleSet::new([ModuleId::new("element")]))
        .unwrap();

    assert_eq!(
        resolved.order(),
        [ModuleId::new("combat"), ModuleId::new("element")]
    );
    assert_eq!(
        app.world().resource::<InstallLog>().0,
        ["combat", "element"]
    );
}

#[test]
fn selection_order_does_not_change_install_order() {
    let forward = registry();
    let mut first = app_with_log();
    forward
        .apply(
            &mut first,
            &ModuleSet::new([ModuleId::new("combat"), ModuleId::new("vehicles")]),
        )
        .unwrap();

    let backward = registry();
    let mut second = app_with_log();
    backward
        .apply(
            &mut second,
            &ModuleSet::new([ModuleId::new("vehicles"), ModuleId::new("combat")]),
        )
        .unwrap();

    assert_eq!(
        first.world().resource::<InstallLog>().0,
        second.world().resource::<InstallLog>().0
    );
    assert_eq!(
        first.world().resource::<InstallLog>().0,
        ["combat", "vehicles"]
    );
}

#[test]
fn an_unregistered_selected_module_is_refused_by_name() {
    let registry = registry();
    let set = ModuleSet::new([ModuleId::new("vehicles"), ModuleId::new("magic")]);

    assert_eq!(
        registry.resolve(&set),
        Err(ResolveError::UnknownModule {
            id: ModuleId::new("magic"),
        })
    );
}

#[test]
fn a_requirement_that_is_not_registered_is_refused_with_both_names() {
    let mut registry = ModuleRegistry::new();
    registry.register(module("element", &[COMBAT])).unwrap();

    assert_eq!(
        registry.resolve(&ModuleSet::new([ModuleId::new("element")])),
        Err(ResolveError::MissingRequirement {
            module: ModuleId::new("element"),
            requires: ModuleId::new("combat"),
        })
    );
}

#[test]
fn a_requirement_cycle_is_refused_and_installs_nothing() {
    const A: ModuleId = ModuleId::new("a");
    const B: ModuleId = ModuleId::new("b");
    let mut registry = ModuleRegistry::new();
    registry
        .register(module("a", &[B]))
        .unwrap()
        .register(module("b", &[A]))
        .unwrap();

    let mut app = app_with_log();
    let error = registry
        .apply(&mut app, &ModuleSet::new([ModuleId::new("a")]))
        .unwrap_err();

    assert_eq!(
        error,
        ResolveError::RequirementCycle {
            modules: vec![ModuleId::new("a"), ModuleId::new("b")],
        }
    );
    assert!(app.world().resource::<InstallLog>().0.is_empty());
}

#[test]
fn registering_a_duplicate_module_id_is_refused() {
    let mut registry = ModuleRegistry::new();
    registry.register(module("combat", &[])).unwrap();

    assert_eq!(
        registry.register(module("combat", &[])).unwrap_err(),
        RegistryError::DuplicateModule {
            id: ModuleId::new("combat"),
        }
    );
}
