use ludifex_world::{
    Aabb, Command, CommandOutcome, EvaluationPoint, Modifier, ModuleName, Reaction, ReactionTable,
    Rule, Scope, ScopeId, ScopeKind, Tag, Tags, Verdict, World, WorldError, apply,
};

fn scope(kind: ScopeKind, min: [f64; 3], max: [f64; 3], tags: &[&str], modules: &[&str]) -> Scope {
    Scope {
        kind,
        volume: Aabb::new(min, max),
        tags: Tags::from_names(tags.iter().copied()),
        modules: modules.iter().map(|name| ModuleName::new(*name)).collect(),
    }
}

fn add_scope(world: &mut World, scope: Scope) -> ScopeId {
    match apply(world, Command::AddScope { scope }).unwrap() {
        CommandOutcome::ScopeAdded(id) => id,
        other => panic!("expected ScopeAdded, got {other:?}"),
    }
}

fn act(
    world: &mut World,
    at: [f64; 3],
    tags: &[&str],
    module: &str,
) -> Result<CommandOutcome, WorldError> {
    apply(
        world,
        Command::Act {
            at,
            tags: Tags::from_names(tags.iter().copied()),
            module: ModuleName::new(module),
        },
    )
}

fn rule(action: &str, source: &str, reaction: Reaction) -> Rule {
    Rule {
        action: Tag::new(action),
        source: Tag::new(source),
        at: EvaluationPoint::Actor,
        reaction,
    }
}

#[test]
fn tags_at_is_the_union_of_scopes_at_the_point() {
    let mut world = World::new();
    let first = add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            &["fire"],
            &[],
        ),
    );
    let second = add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            &["ice"],
            &[],
        ),
    );
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [5.0, 5.0, 5.0],
            [6.0, 6.0, 6.0],
            &["poison"],
            &[],
        ),
    );

    assert_eq!(world.scopes_at([0.5, 0.5, 0.5]), vec![first, second]);
    assert_eq!(
        world.tags_at([0.5, 0.5, 0.5]),
        Tags::from_names(["fire", "ice"])
    );
    assert_eq!(
        world.tags_at([1.0, 1.0, 1.0]),
        Tags::from_names(["fire", "ice"])
    );
    assert_eq!(world.tags_at([5.5, 5.5, 5.5]), Tags::from_names(["poison"]));
    assert!(world.tags_at([2.0, 2.0, 2.0]).is_empty());
    assert_eq!(world.scopes_at([2.0, 2.0, 2.0]), Vec::<ScopeId>::new());
}

#[test]
fn an_anti_magic_scope_refuses_a_magic_action() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["anti_magic"],
            &[],
        ),
    );
    world.set_reaction_table(ReactionTable::new(vec![rule(
        "magic",
        "anti_magic",
        Reaction::Deny,
    )]));

    let refused = act(&mut world, [1.0, 1.0, 1.0], &["magic"], "magic").unwrap_err();
    assert_eq!(
        refused,
        WorldError::ReactionDenied {
            action: Tag::new("magic"),
            scope_tag: Tag::new("anti_magic"),
        }
    );
    assert!(act(&mut world, [1.0, 1.0, 1.0], &["strike"], "combat").is_ok());
    assert!(act(&mut world, [9.0, 9.0, 9.0], &["magic"], "magic").is_ok());
}

#[test]
fn veto_wins_over_a_granting_scope() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["blessing"],
            &[],
        ),
    );
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["anti_magic"],
            &[],
        ),
    );
    // The granting row comes first and still loses to the deny.
    world.set_reaction_table(ReactionTable::new(vec![
        rule("magic", "blessing", Reaction::Allow),
        rule("magic", "anti_magic", Reaction::Deny),
    ]));

    assert_eq!(
        act(&mut world, [1.0, 1.0, 1.0], &["magic"], "magic").unwrap_err(),
        WorldError::ReactionDenied {
            action: Tag::new("magic"),
            scope_tag: Tag::new("anti_magic"),
        }
    );
}

#[test]
fn a_suppress_rule_suppresses_the_denying_scope() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["anti_magic"],
            &[],
        ),
    );
    world.set_reaction_table(ReactionTable::new(vec![
        rule("magic", "anti_magic", Reaction::Deny),
        rule(
            "holy",
            "anti_magic",
            Reaction::Suppress {
                tag: Tag::new("anti_magic"),
            },
        ),
    ]));

    assert!(act(&mut world, [1.0, 1.0, 1.0], &["magic"], "magic").is_err());
    assert_eq!(
        act(&mut world, [1.0, 1.0, 1.0], &["magic", "holy"], "magic").unwrap(),
        CommandOutcome::Acted(Verdict::default())
    );
}

#[test]
fn modifiers_stack_in_table_order() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["fire", "ice"],
            &[],
        ),
    );
    world.set_reaction_table(ReactionTable::new(vec![
        rule(
            "strike",
            "ice",
            Reaction::Modify {
                stat: "damage".to_string(),
                delta: -0.5,
            },
        ),
        rule(
            "strike",
            "fire",
            Reaction::Modify {
                stat: "damage".to_string(),
                delta: 1.5,
            },
        ),
        rule(
            "strike",
            "fire",
            Reaction::Modify {
                stat: "range".to_string(),
                delta: 2.0,
            },
        ),
    ]));

    assert_eq!(
        act(&mut world, [1.0, 1.0, 1.0], &["strike"], "combat").unwrap(),
        CommandOutcome::Acted(Verdict {
            modifiers: vec![
                Modifier {
                    stat: "damage".to_string(),
                    delta: -0.5,
                },
                Modifier {
                    stat: "damage".to_string(),
                    delta: 1.5,
                },
                Modifier {
                    stat: "range".to_string(),
                    delta: 2.0,
                },
            ],
        })
    );
}

#[test]
fn a_scope_without_the_module_refuses_its_action() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &[],
            &["combat"],
        ),
    );

    assert_eq!(
        act(&mut world, [1.0, 1.0, 1.0], &[], "magic").unwrap_err(),
        WorldError::ModuleNotInScope {
            module: ModuleName::new("magic"),
        }
    );
    assert!(act(&mut world, [1.0, 1.0, 1.0], &[], "combat").is_ok());
    assert!(act(&mut world, [9.0, 9.0, 9.0], &[], "magic").is_ok());
}

#[test]
fn moving_a_scope_moves_its_refusal_boundary() {
    let mut world = World::new();
    let id = add_scope(
        &mut world,
        scope(
            ScopeKind::Domain,
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            &["anti_magic"],
            &[],
        ),
    );
    world.set_reaction_table(ReactionTable::new(vec![rule(
        "magic",
        "anti_magic",
        Reaction::Deny,
    )]));

    assert!(act(&mut world, [0.5, 0.5, 0.5], &["magic"], "magic").is_err());

    assert_eq!(
        apply(
            &mut world,
            Command::MoveScope {
                scope: id,
                offset: [10.0, 0.0, 0.0],
            },
        )
        .unwrap(),
        CommandOutcome::ScopeMoved(id)
    );
    assert!(act(&mut world, [0.5, 0.5, 0.5], &["magic"], "magic").is_ok());
    assert!(act(&mut world, [10.5, 0.5, 0.5], &["magic"], "magic").is_err());

    assert_eq!(
        apply(&mut world, Command::RemoveScope { scope: id }).unwrap(),
        CommandOutcome::ScopeRemoved(id)
    );
    assert!(act(&mut world, [10.5, 0.5, 0.5], &["magic"], "magic").is_ok());
    assert!(world.scope(id).is_none());
}

#[test]
fn a_plot_scope_uses_the_same_reaction_table() {
    let mut world = World::new();
    add_scope(
        &mut world,
        scope(
            ScopeKind::Plot,
            [0.0, 0.0, 0.0],
            [4.0, 4.0, 4.0],
            &["no_build"],
            &[],
        ),
    );
    world.set_reaction_table(ReactionTable::new(vec![rule(
        "build",
        "no_build",
        Reaction::Deny,
    )]));

    assert_eq!(
        act(&mut world, [1.0, 1.0, 1.0], &["build"], "building").unwrap_err(),
        WorldError::ReactionDenied {
            action: Tag::new("build"),
            scope_tag: Tag::new("no_build"),
        }
    );
    assert!(act(&mut world, [9.0, 9.0, 9.0], &["build"], "building").is_ok());
}
