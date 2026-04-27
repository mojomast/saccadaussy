use clap::{Parser, ValueEnum};
use saccada::{
    ItemTemplate, LostItemCase, SaccadaPlanner, SearchUrgency, SearchZone, VisualAttribute,
    ZoneKind,
};

#[derive(Parser)]
#[command(name = "saccada")]
#[command(about = "Visual-search rule engine for lost-item recovery")]
#[command(version)]
struct Cli {
    /// Missing item category, e.g. keys, wallet, glasses, medication.
    #[arg(short, long, default_value = "keys")]
    item: String,

    /// Urgency mode for escalation guardrails.
    #[arg(short, long, value_enum, default_value_t = CliUrgency::Normal)]
    urgency: CliUrgency,

    /// Emit a compact example plan.
    #[arg(long)]
    example: bool,
}

#[derive(Copy, Clone, Debug, ValueEnum)]
enum CliUrgency {
    Low,
    Normal,
    Deadline,
    Safety,
    Medication,
    Identity,
    Security,
}

impl From<CliUrgency> for SearchUrgency {
    fn from(value: CliUrgency) -> Self {
        match value {
            CliUrgency::Low => SearchUrgency::Low,
            CliUrgency::Normal => SearchUrgency::Normal,
            CliUrgency::Deadline => SearchUrgency::Deadline,
            CliUrgency::Safety => SearchUrgency::SafetyCritical,
            CliUrgency::Medication => SearchUrgency::Medication,
            CliUrgency::Identity => SearchUrgency::IdentityDocument,
            CliUrgency::Security => SearchUrgency::SecurityKey,
        }
    }
}

fn main() {
    let cli = Cli::parse();
    let case = demo_case(&cli.item, cli.urgency.into());
    let plan = SaccadaPlanner::new().plan(&case);

    println!("Saccada search pathway for: {}", cli.item);
    println!("Failure mode: {}", plan.primary_failure_mode);
    println!("Confidence: {:.2}", plan.confidence);
    println!("Next moves:");
    for (idx, step) in plan.next_three_moves().iter().enumerate() {
        println!("{}. {}", idx + 1, step.action);
        println!("   principle: {}", step.visual_search_principle);
        println!("   rationale: {}", step.rationale);
    }
    if cli.example && !plan.target_template_variants.is_empty() {
        println!("Template variants:");
        for variant in &plan.target_template_variants {
            println!("- {variant}");
        }
    }
    if !plan.escalation.is_empty() {
        println!("Escalation:");
        for step in &plan.escalation {
            println!("- {}", step.action);
        }
    }
}

fn demo_case(item_name: &str, urgency: SearchUrgency) -> LostItemCase {
    let item = ItemTemplate::new(item_name)
        .with_attribute(VisualAttribute::PartialCue(
            "edge, glint, or rectangular outline".to_string(),
        ))
        .likely_container("bag or pocket")
        .likely_surface("entry/desk surface")
        .alternate_appearance("inside a case or partly covered".to_string())
        .may_be_inside(true)
        .may_be_covered(true);

    LostItemCase::new(item)
        .urgency(urgency)
        .with_zone(
            SearchZone::new(
                "entry",
                "entry transition surface",
                ZoneKind::DoorwayTransition,
                0.55,
                0.25,
                0.8,
                0.25,
            )
            .normal_home(true)
            .last_context_match(true),
        )
        .with_zone(SearchZone::new(
            "bag",
            "current bag",
            ZoneKind::Bag,
            0.45,
            0.8,
            0.5,
            0.75,
        ))
        .with_zone(SearchZone::new(
            "couch",
            "couch/chair seam",
            ZoneKind::CouchOrChair,
            0.28,
            0.5,
            0.55,
            0.85,
        ))
}
