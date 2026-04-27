# Saccada

Saccada is a Rust library and thin CLI for lost-item recovery using visual-search science. It turns a case such as "I cannot find my keys / wallet / medication / document" into an explainable search pathway: target-template variants, ranked zones, anti-revisit controls, occlusion/crowding protocols, calm-mode safeguards, and escalation steps for safety-sensitive losses.

The package is intended for local-first applications. It does not use cameras, trackers, cloud services, databases, or external APIs.

## Features

- **Target-template modeling**: category, visual attributes, partial cues, container/case cues, likely surfaces, and alternate appearances.
- **Scene scoring**: deterministic ranking of rooms, surfaces, bags, drawers, paper piles, vehicles, shared spaces, and transition zones using prior probability, clutter, visibility, occlusion, normal-home status, and last-context match.
- **Fixation route planning**: ordered `SearchStep`s with one-pass scan instructions and stop conditions.
- **Anti-revisit memory**: prior searches lower zone priority unless the new pass changes template, light, angle, or physical access.
- **Interventions**: lighting/view-angle changes, clear staging surfaces, physical emptying of containers, neutral shared-space questions, and break recommendations.
- **Urgency escalation**: medication, identity documents, security keys, public-place boundaries, suspected theft, and child/pet hazards receive explicit non-search guardrails.

## Install / build

```bash
cargo install --path .
```

For development:

```bash
export PATH="$HOME/.cargo/bin:$PATH"
cargo fmt
cargo test
cargo build --release
```

## Library usage

```rust
use saccada::{
    ItemTemplate, LostItemCase, SaccadaPlanner, SearchUrgency, SearchZone,
    VisualAttribute, ZoneKind,
};

let item = ItemTemplate::new("keys")
    .with_attribute(VisualAttribute::Color("brass glint".into()))
    .with_attribute(VisualAttribute::ContainerCue("black pouch".into()))
    .likely_container("jacket pocket")
    .likely_surface("entry bowl")
    .alternate_appearance("only one metal edge visible".into())
    .may_be_inside(true)
    .may_be_covered(true);

let case = LostItemCase::new(item)
    .urgency(SearchUrgency::Normal)
    .with_zone(
        SearchZone::new(
            "entry",
            "entry bowl",
            ZoneKind::DoorwayTransition,
            0.55,
            0.2,
            0.8,
            0.2,
        )
        .normal_home(true)
        .last_context_match(true),
    )
    .with_zone(SearchZone::new(
        "bag",
        "work bag",
        ZoneKind::Bag,
        0.38,
        0.8,
        0.45,
        0.75,
    ));

let plan = SaccadaPlanner::new().plan(&case);
for step in plan.next_three_moves() {
    println!("{}", step.action);
    println!("why: {}", step.rationale);
    println!("principle: {}", step.visual_search_principle);
}
```

## CLI usage

The CLI is intentionally thin and demonstrates the library engine:

```bash
saccada --item wallet --example
saccada --item medication --urgency medication
saccada --help
```

Example output includes the primary failure mode, confidence, next moves, visual-search principles, rationales, optional template variants, and escalation steps.

## Architecture

Core code lives in `src/lib.rs`.

- `LostItemCase`: full search episode, including item template, candidate zones, history, urgency, and safety flags.
- `ItemTemplate`: target category plus visual attributes, containers, surfaces, alternate appearances, and inside/covered flags.
- `SearchZone`: place to inspect with kind, prior probability, clutter, visibility, occlusion, normal-home, shared-space, and last-context flags.
- `SearchHistory` / `SearchPass`: anti-revisit memory and fatigue/panic state.
- `SaccadaPlanner` / `SearchPlanner`: deterministic rule engine with `plan(&LostItemCase) -> SearchPlan`.
- `SearchPlan`: primary failure mode, confidence, ordered steps, interventions, escalation cards, and target-template variants.
- `SearchStep`: every action includes a rationale and visual-search principle for explainability.

The ranking helper `score_zone` and revisit helper `revisit_allowed` are public and unit-testable.

## Test command

```bash
export PATH="$HOME/.cargo/bin:$PATH" && cargo test
```

The suite includes domain-specific unit tests for template variants, scoring, anti-revisit behavior, clutter protocols, calm mode, urgent escalation, public-place loss, lighting intervention, shared-space scripts, and CLI integration tests.

## Privacy and scope

Saccada is not a Bluetooth tracker, inventory manager, camera system, decluttering lifecycle app, or medical diagnostic tool. It is a local rule engine for making a human visual search less random and less panic-driven.
