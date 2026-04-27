//! Saccada: deterministic visual-search planning for lost-item recovery.
//!
//! The crate models a lost-item episode as a small, local rule-engine problem:
//! target templates, scene priors, clutter/occlusion, anti-revisit history,
//! calm/fatigue controls, and escalation for urgent safety cases.

use std::cmp::Ordering;
use std::collections::{BTreeSet, HashSet};

/// How urgent or safety-sensitive the missing item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SearchUrgency {
    Low,
    Normal,
    Deadline,
    SafetyCritical,
    Medication,
    IdentityDocument,
    SecurityKey,
}

impl SearchUrgency {
    /// True when the plan should include early non-search escalation.
    pub fn requires_escalation(self) -> bool {
        matches!(
            self,
            SearchUrgency::SafetyCritical
                | SearchUrgency::Medication
                | SearchUrgency::IdentityDocument
                | SearchUrgency::SecurityKey
        )
    }

    fn pressure_bonus(self) -> f32 {
        match self {
            SearchUrgency::Low => 0.0,
            SearchUrgency::Normal => 0.03,
            SearchUrgency::Deadline => 0.07,
            SearchUrgency::SafetyCritical
            | SearchUrgency::Medication
            | SearchUrgency::IdentityDocument
            | SearchUrgency::SecurityKey => 0.12,
        }
    }
}

/// Broad zone categories used by contextual-cueing and occlusion rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ZoneKind {
    Room,
    Surface,
    Container,
    PocketOrClothing,
    Bag,
    Drawer,
    Shelf,
    CouchOrChair,
    Bed,
    Vehicle,
    DoorwayTransition,
    PaperPile,
    SharedSpace,
    PublicPlace,
    Unknown,
}

/// Target cues that can guide a fixation pass.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum VisualAttribute {
    Color(String),
    Shape(String),
    Size(String),
    Material(String),
    DistinctiveMark(String),
    PartialCue(String),
    ContainerCue(String),
    AssociatedObject(String),
    SoundOrWeight(String),
    NegativeSpace(String),
}

impl VisualAttribute {
    fn label(&self) -> String {
        match self {
            VisualAttribute::Color(v) => format!("color: {v}"),
            VisualAttribute::Shape(v) => format!("shape: {v}"),
            VisualAttribute::Size(v) => format!("size: {v}"),
            VisualAttribute::Material(v) => format!("material: {v}"),
            VisualAttribute::DistinctiveMark(v) => format!("distinctive mark: {v}"),
            VisualAttribute::PartialCue(v) => format!("partial cue: {v}"),
            VisualAttribute::ContainerCue(v) => format!("container cue: {v}"),
            VisualAttribute::AssociatedObject(v) => format!("associated object: {v}"),
            VisualAttribute::SoundOrWeight(v) => format!("sound/weight cue: {v}"),
            VisualAttribute::NegativeSpace(v) => format!("negative-space cue: {v}"),
        }
    }
}

/// The mental search image for the missing target.
#[derive(Debug, Clone, PartialEq)]
pub struct ItemTemplate {
    pub category: String,
    pub attributes: Vec<VisualAttribute>,
    pub likely_containers: Vec<String>,
    pub likely_surfaces: Vec<String>,
    pub alternate_appearances: Vec<String>,
    pub similar_distractors: Vec<String>,
    pub may_be_inside: bool,
    pub may_be_covered: bool,
}

impl ItemTemplate {
    pub fn new(category: impl Into<String>) -> Self {
        Self {
            category: category.into(),
            attributes: Vec::new(),
            likely_containers: Vec::new(),
            likely_surfaces: Vec::new(),
            alternate_appearances: Vec::new(),
            similar_distractors: Vec::new(),
            may_be_inside: false,
            may_be_covered: false,
        }
    }

    pub fn with_attribute(mut self, attribute: VisualAttribute) -> Self {
        self.attributes.push(attribute);
        self
    }

    pub fn likely_container(mut self, container: impl Into<String>) -> Self {
        self.likely_containers.push(container.into());
        self
    }

    pub fn likely_surface(mut self, surface: impl Into<String>) -> Self {
        self.likely_surfaces.push(surface.into());
        self
    }

    pub fn alternate_appearance(mut self, appearance: impl Into<String>) -> Self {
        self.alternate_appearances.push(appearance.into());
        self
    }

    pub fn may_be_inside(mut self, value: bool) -> Self {
        self.may_be_inside = value;
        self
    }

    pub fn may_be_covered(mut self, value: bool) -> Self {
        self.may_be_covered = value;
        self
    }
}

/// A candidate place to inspect.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchZone {
    pub id: String,
    pub label: String,
    pub kind: ZoneKind,
    /// Prior probability from 0.0 to 1.0.
    pub prior_probability: f32,
    /// Visual clutter/crowding from 0.0 (clear) to 1.0 (crowded).
    pub clutter: f32,
    /// Lighting quality from 0.0 (dark) to 1.0 (excellent).
    pub visibility: f32,
    /// Occlusion risk from 0.0 to 1.0.
    pub occlusion_risk: f32,
    pub normal_home: bool,
    pub shared_space: bool,
    pub last_context_match: bool,
}

impl SearchZone {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        label: impl Into<String>,
        kind: ZoneKind,
        prior_probability: f32,
        clutter: f32,
        visibility: f32,
        occlusion_risk: f32,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            kind,
            prior_probability,
            clutter,
            visibility,
            occlusion_risk,
            normal_home: false,
            shared_space: false,
            last_context_match: false,
        }
    }

    pub fn normal_home(mut self, value: bool) -> Self {
        self.normal_home = value;
        self
    }

    pub fn shared_space(mut self, value: bool) -> Self {
        self.shared_space = value;
        self
    }

    pub fn last_context_match(mut self, value: bool) -> Self {
        self.last_context_match = value;
        self
    }
}

/// A previous pass through a zone, used to prevent loops.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchPass {
    pub zone_id: String,
    pub template_used: String,
    pub method: String,
    pub changed_angle: bool,
    pub changed_lighting: bool,
    pub physically_moved_objects: bool,
    pub confidence: f32,
    pub found: bool,
}

impl SearchPass {
    pub fn visual(zone_id: impl Into<String>, confidence: f32) -> Self {
        Self {
            zone_id: zone_id.into(),
            template_used: "original template".to_string(),
            method: "visual scan".to_string(),
            changed_angle: false,
            changed_lighting: false,
            physically_moved_objects: false,
            confidence,
            found: false,
        }
    }
}

/// Search history and current stress/fatigue state.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchHistory {
    pub passes: Vec<SearchPass>,
    pub panic_loop: bool,
    pub fatigue_minutes: u32,
}

impl SearchHistory {
    pub fn new() -> Self {
        Self {
            passes: Vec::new(),
            panic_loop: false,
            fatigue_minutes: 0,
        }
    }

    pub fn with_pass(mut self, pass: SearchPass) -> Self {
        self.passes.push(pass);
        self
    }

    pub fn panic_loop(mut self, value: bool) -> Self {
        self.panic_loop = value;
        self
    }

    pub fn fatigue_minutes(mut self, minutes: u32) -> Self {
        self.fatigue_minutes = minutes;
        self
    }

    pub fn passes_for<'a>(&'a self, zone_id: &'a str) -> impl Iterator<Item = &'a SearchPass> + 'a {
        self.passes.iter().filter(move |p| p.zone_id == zone_id)
    }
}

impl Default for SearchHistory {
    fn default() -> Self {
        Self::new()
    }
}

/// A full lost-item case.
#[derive(Debug, Clone, PartialEq)]
pub struct LostItemCase {
    pub item: ItemTemplate,
    pub zones: Vec<SearchZone>,
    pub history: SearchHistory,
    pub urgency: SearchUrgency,
    pub last_confident_sighting: Option<String>,
    pub emotional_state: Option<String>,
    pub public_place_possible: bool,
    pub suspected_theft: bool,
    pub child_or_pet_hazard: bool,
}

impl LostItemCase {
    pub fn new(item: ItemTemplate) -> Self {
        Self {
            item,
            zones: Vec::new(),
            history: SearchHistory::new(),
            urgency: SearchUrgency::Normal,
            last_confident_sighting: None,
            emotional_state: None,
            public_place_possible: false,
            suspected_theft: false,
            child_or_pet_hazard: false,
        }
    }

    pub fn with_zone(mut self, zone: SearchZone) -> Self {
        self.zones.push(zone);
        self
    }

    pub fn urgency(mut self, urgency: SearchUrgency) -> Self {
        self.urgency = urgency;
        self
    }

    pub fn history(mut self, history: SearchHistory) -> Self {
        self.history = history;
        self
    }
}

/// One explainable action in the plan.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchStep {
    pub zone_id: Option<String>,
    pub zone_label: Option<String>,
    pub action: String,
    pub rationale: String,
    pub visual_search_principle: String,
    pub score: f32,
    pub template_variant: String,
}

/// Planner output.
#[derive(Debug, Clone, PartialEq)]
pub struct SearchPlan {
    pub primary_failure_mode: String,
    pub confidence: f32,
    pub steps: Vec<SearchStep>,
    pub interventions: Vec<SearchStep>,
    pub escalation: Vec<SearchStep>,
    pub target_template_variants: Vec<String>,
}

impl SearchPlan {
    /// Convenience for product surfaces that only want a pathway card.
    pub fn next_three_moves(&self) -> Vec<&SearchStep> {
        self.steps.iter().take(3).collect()
    }
}

/// Deterministic rule engine for Saccada plans.
#[derive(Debug, Clone, Default)]
pub struct SaccadaPlanner;

/// Alias for callers that prefer generic naming.
pub type SearchPlanner = SaccadaPlanner;

impl SaccadaPlanner {
    pub fn new() -> Self {
        Self
    }

    /// Build a ranked, explainable lost-item recovery plan.
    pub fn plan(&self, case: &LostItemCase) -> SearchPlan {
        let mut target_template_variants = template_variants(&case.item);
        if target_template_variants.is_empty() {
            target_template_variants
                .push(format!("look for the {} by category", case.item.category));
        }

        let mut zone_scores: Vec<(&SearchZone, f32)> = case
            .zones
            .iter()
            .map(|zone| (zone, score_zone(zone, case)))
            .collect();
        zone_scores.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(Ordering::Equal));

        let primary_failure_mode = infer_failure_mode(case, &zone_scores);
        let confidence = if zone_scores.is_empty() {
            0.25
        } else {
            clamp01(zone_scores[0].1)
        };

        let mut steps = Vec::new();
        for (zone, score) in
            zone_scores
                .into_iter()
                .take(if case.history.panic_loop { 3 } else { 6 })
        {
            steps.push(step_for_zone(case, zone, score, &target_template_variants));
        }

        if case.history.panic_loop || case.history.fatigue_minutes >= 20 {
            steps.insert(0, calm_reset_step(case.history.fatigue_minutes));
        }

        if steps.is_empty() {
            steps.push(SearchStep {
                zone_id: None,
                zone_label: None,
                action: "Reconstruct the last five object transitions, then add candidate zones before scanning.".to_string(),
                rationale: "No zones were provided, so random visual search would invite looping.".to_string(),
                visual_search_principle: "Memory-guided search and scene gist beat unguided sweeping.".to_string(),
                score: 0.3,
                template_variant: target_template_variants[0].clone(),
            });
        }

        let interventions = interventions(case);
        let escalation = escalation_steps(case);

        SearchPlan {
            primary_failure_mode,
            confidence,
            steps,
            interventions,
            escalation,
            target_template_variants,
        }
    }
}

/// Score a candidate zone. Public so tests and applications can explain ranking.
pub fn score_zone(zone: &SearchZone, case: &LostItemCase) -> f32 {
    let mut score = clamp01(zone.prior_probability);

    if zone.normal_home {
        score += 0.12;
    }
    if zone.last_context_match {
        score += 0.18;
    }
    if matches!(
        zone.kind,
        ZoneKind::DoorwayTransition | ZoneKind::PocketOrClothing
    ) {
        score += 0.08;
    }
    if matches!(
        zone.kind,
        ZoneKind::Bag | ZoneKind::Drawer | ZoneKind::PaperPile
    ) && case.item.may_be_inside
    {
        score += 0.09;
    }
    if matches!(
        zone.kind,
        ZoneKind::CouchOrChair | ZoneKind::Bed | ZoneKind::PaperPile
    ) && case.item.may_be_covered
    {
        score += 0.08;
    }

    score += zone.occlusion_risk * 0.10;
    score -= zone.clutter * 0.08;
    score += zone.visibility * 0.05;
    score += case.urgency.pressure_bonus();

    let mut revisits = 0;
    for pass in case.history.passes_for(&zone.id) {
        revisits += 1;
        let high_quality = pass.confidence >= 0.72
            && (pass.physically_moved_objects || pass.changed_angle || pass.changed_lighting);
        if pass.found {
            score -= 0.7;
        } else if high_quality {
            score -= 0.45;
        } else {
            score -= 0.16;
            if zone.occlusion_risk > 0.55 && !pass.physically_moved_objects {
                score += 0.10;
            }
            if zone.visibility < 0.45 && !pass.changed_lighting {
                score += 0.06;
            }
        }
    }
    if revisits > 1 {
        score -= (revisits as f32 - 1.0) * 0.08;
    }

    clamp01(score)
}

/// Whether a revisit is justified by a changed search method/template.
pub fn revisit_allowed(zone_id: &str, history: &SearchHistory, proposed_method: &str) -> bool {
    let passes: Vec<&SearchPass> = history.passes_for(zone_id).collect();
    if passes.is_empty() {
        return true;
    }
    let proposed = proposed_method.to_lowercase();
    passes.iter().any(|p| {
        !p.physically_moved_objects && proposed.contains("empty")
            || !p.changed_angle && proposed.contains("angle")
            || !p.changed_lighting && proposed.contains("light")
            || !proposed.contains(&p.template_used.to_lowercase())
    })
}

/// Generate alternate target templates from attributes and item properties.
pub fn template_variants(item: &ItemTemplate) -> Vec<String> {
    let mut variants = BTreeSet::new();
    variants.insert(format!("canonical {}", item.category));
    for attribute in &item.attributes {
        variants.insert(format!("scan for {}", attribute.label()));
    }
    for container in &item.likely_containers {
        variants.insert(format!(
            "search for the {} container/case, not just the bare item",
            container
        ));
    }
    for surface in &item.likely_surfaces {
        variants.insert(format!("check normal surface: {surface}"));
    }
    for appearance in &item.alternate_appearances {
        variants.insert(format!("alternate appearance: {appearance}"));
    }
    if item.may_be_covered {
        variants.insert("look for partial edges, bulges, or lifted corners".to_string());
    }
    if item.may_be_inside {
        variants
            .insert("look for containment signs: weight, lump, zipper, pocket outline".to_string());
    }
    variants.into_iter().collect()
}

fn step_for_zone(
    case: &LostItemCase,
    zone: &SearchZone,
    score: f32,
    template_variants: &[String],
) -> SearchStep {
    let has_prior_pass = case.history.passes_for(&zone.id).next().is_some();
    let mut action = match zone.kind {
        ZoneKind::Bag | ZoneKind::Drawer if zone.clutter > 0.45 || zone.occlusion_risk > 0.5 => {
            format!(
                "Empty {} onto a clear surface; inspect items once left-to-right.",
                zone.label
            )
        }
        ZoneKind::PaperPile if zone.clutter > 0.35 => {
            format!(
                "Lift {} in small batches; search for edges/partial cues before reading text.",
                zone.label
            )
        }
        ZoneKind::CouchOrChair | ZoneKind::Bed if zone.occlusion_risk > 0.45 => {
            format!(
                "Check under, behind, and between cushions/folds at {}.",
                zone.label
            )
        }
        ZoneKind::DoorwayTransition => format!(
            "Inspect transition nest {}: bowl, ledge, floor edge, hook, and nearby bag drop.",
            zone.label
        ),
        ZoneKind::SharedSpace if zone.shared_space => format!(
            "Search {} once, then ask a neutral movement-history question.",
            zone.label
        ),
        _ => format!(
            "Fixate {} with a deliberate one-pass grid before moving on.",
            zone.label
        ),
    };

    if has_prior_pass {
        action.push_str(
            " This is a changed-pass revisit: alter template, angle, lighting, or physical access.",
        );
    }
    if zone.visibility < 0.45 {
        action.push_str(" Add light or change viewing angle before declaring it clear.");
    }

    SearchStep {
        zone_id: Some(zone.id.clone()),
        zone_label: Some(zone.label.clone()),
        action,
        rationale: zone_rationale(case, zone, has_prior_pass),
        visual_search_principle: principle_for_zone(zone, has_prior_pass),
        score,
        template_variant: choose_template_variant(zone, template_variants),
    }
}

fn choose_template_variant(zone: &SearchZone, variants: &[String]) -> String {
    if variants.is_empty() {
        return "canonical target".to_string();
    }
    let needle = match zone.kind {
        ZoneKind::Bag | ZoneKind::Drawer | ZoneKind::PocketOrClothing => "containment",
        ZoneKind::PaperPile => "partial",
        _ if zone.occlusion_risk > 0.55 => "partial",
        _ => "scan for",
    };
    variants
        .iter()
        .find(|v| v.to_lowercase().contains(needle))
        .cloned()
        .unwrap_or_else(|| variants[0].clone())
}

fn zone_rationale(case: &LostItemCase, zone: &SearchZone, has_prior_pass: bool) -> String {
    let mut parts = Vec::new();
    if zone.last_context_match {
        parts.push("matches the last-context route".to_string());
    }
    if zone.normal_home {
        parts.push("is a habitual home".to_string());
    }
    if zone.occlusion_risk > 0.55 {
        parts.push("has high under/behind/inside risk".to_string());
    }
    if zone.clutter > 0.55 {
        parts.push("has visual crowding that lowers scan sensitivity".to_string());
    }
    if has_prior_pass {
        parts.push("was already searched, so a changed method is required".to_string());
    }
    if case.urgency.requires_escalation() {
        parts.push("urgency favors high-yield checks with early escalation".to_string());
    }
    if parts.is_empty() {
        "ranked by scene prior and visibility for a controlled fixation pass".to_string()
    } else {
        parts.join("; ")
    }
}

fn principle_for_zone(zone: &SearchZone, has_prior_pass: bool) -> String {
    if has_prior_pass {
        "Revisit cost: do not repeat the same scan unless template or access changes.".to_string()
    } else if zone.clutter > 0.55 {
        "Visual crowding: physical separation improves signal detection.".to_string()
    } else if zone.occlusion_risk > 0.55 {
        "Occlusion and change blindness: hidden objects need viewpoint/access changes.".to_string()
    } else if zone.last_context_match {
        "Contextual cueing: transitions and interruptions carry strong priors.".to_string()
    } else {
        "Guided search: stable fixations beat broad anxious sweeping.".to_string()
    }
}

fn interventions(case: &LostItemCase) -> Vec<SearchStep> {
    let mut out = Vec::new();
    let any_dark = case.zones.iter().any(|z| z.visibility < 0.45);
    let any_cluttered_container = case.zones.iter().any(|z| {
        matches!(
            z.kind,
            ZoneKind::Bag | ZoneKind::Drawer | ZoneKind::PaperPile
        ) && z.clutter > 0.5
    });
    let any_shared = case
        .zones
        .iter()
        .any(|z| z.shared_space || matches!(z.kind, ZoneKind::SharedSpace));

    if any_dark {
        out.push(intervention(
            "Change lighting/viewing angle for dark zones before rechecking.",
            "Low visibility creates misses even in correct locations.",
            "Search asymmetry and contrast sensitivity",
        ));
    }
    if any_cluttered_container {
        out.push(intervention(
            "Use a clear staging surface; empty small containers instead of poking inside.",
            "Crowded containers have poor visual sensitivity.",
            "Visual crowding and signal detection",
        ));
    }
    if any_shared {
        out.push(intervention(
            "Ask: 'Have you seen this item move today, or did you need this surface?'",
            "Neutral scripts recover handoff/context without blame.",
            "Shared-space coordination and memory cueing",
        ));
    }
    if case.history.fatigue_minutes >= 20 {
        out.push(intervention(
            "Take a five-minute break, drink water, then resume with only the top three steps.",
            "Fatigue narrows attention and increases repeat scanning.",
            "Stress-induced attentional narrowing",
        ));
    }
    out
}

fn intervention(action: &str, rationale: &str, principle: &str) -> SearchStep {
    SearchStep {
        zone_id: None,
        zone_label: None,
        action: action.to_string(),
        rationale: rationale.to_string(),
        visual_search_principle: principle.to_string(),
        score: 0.5,
        template_variant: "intervention".to_string(),
    }
}

fn escalation_steps(case: &LostItemCase) -> Vec<SearchStep> {
    let mut steps = Vec::new();
    match case.urgency {
        SearchUrgency::Medication => steps.push(intervention(
            "If not found after the next high-yield pass, contact pharmacy/clinician or emergency guidance as appropriate.",
            "Medication loss can become time-sensitive; searching should not delay care.",
            "Stopping rule and safety escalation",
        )),
        SearchUrgency::IdentityDocument => steps.push(intervention(
            "Prepare document replacement/security steps; check travel deadline before continuing a long search.",
            "Identity and travel documents have external deadlines and fraud risk.",
            "Stopping rule and risk management",
        )),
        SearchUrgency::SecurityKey => steps.push(intervention(
            "After likely private zones, start key/security mitigation: spare key, lock plan, or lost-property call.",
            "Security keys combine recovery with access-risk management.",
            "Stopping rule and safety escalation",
        )),
        SearchUrgency::SafetyCritical => steps.push(intervention(
            "Prioritize safe replacement/backup over exhaustive searching.",
            "Safety-critical items should not depend on prolonged visual search.",
            "Human factors safety margin",
        )),
        _ => {}
    }
    if case.public_place_possible {
        steps.push(intervention(
            "Call or message likely public lost-property locations now; give item category and distinctive cue.",
            "Public-boundary losses have time decay and may be outside visual-search control.",
            "Scene-boundary transition and stopping rule",
        ));
    }
    if case.suspected_theft {
        steps.push(intervention(
            "Pause accusatory searching; document facts and use appropriate security/reporting channels.",
            "Theft suspicion is not solved by repeated room scans.",
            "Failure-mode switch",
        ));
    }
    if case.child_or_pet_hazard {
        steps.push(intervention(
            "Secure children/pets and check ingestion/choking hazard areas immediately.",
            "Hazard exposure changes the objective from recovery to safety.",
            "Safety-critical prioritization",
        ));
    }
    steps
}

fn calm_reset_step(fatigue_minutes: u32) -> SearchStep {
    let action = if fatigue_minutes >= 20 {
        "Stop the panic loop: take a five-minute reset, then do only the next three steps with a timer."
    } else {
        "Pause for three slow breaths; name the template cue before the next fixation."
    };
    SearchStep {
        zone_id: None,
        zone_label: None,
        action: action.to_string(),
        rationale: "Rushing narrows scan paths and causes repeated low-quality revisits."
            .to_string(),
        visual_search_principle: "Stress-induced attentional narrowing and stopping rules."
            .to_string(),
        score: 1.0,
        template_variant: "calm mode".to_string(),
    }
}

fn infer_failure_mode(case: &LostItemCase, zone_scores: &[(&SearchZone, f32)]) -> String {
    if case.urgency.requires_escalation() || case.public_place_possible || case.child_or_pet_hazard
    {
        return "urgency-driven search with escalation guardrail".to_string();
    }
    if case.history.panic_loop || case.history.fatigue_minutes >= 20 {
        return "panic loop / fatigue narrowing".to_string();
    }
    let searched_zone_ids: HashSet<&str> = case
        .history
        .passes
        .iter()
        .map(|p| p.zone_id.as_str())
        .collect();
    if !searched_zone_ids.is_empty()
        && zone_scores
            .iter()
            .take(3)
            .any(|(z, _)| searched_zone_ids.contains(z.id.as_str()))
    {
        return "revisit requires changed template or access".to_string();
    }
    if zone_scores.iter().any(|(z, _)| z.clutter > 0.6) {
        return "clutter/crowding problem".to_string();
    }
    if zone_scores.iter().any(|(z, _)| z.occlusion_risk > 0.65) {
        return "occlusion/change-blindness problem".to_string();
    }
    if zone_scores.iter().any(|(z, _)| z.last_context_match) {
        return "last-context reconstruction problem".to_string();
    }
    if !case.item.alternate_appearances.is_empty() || !case.item.similar_distractors.is_empty() {
        return "wrong-template search problem".to_string();
    }
    "scene-prior guided search".to_string()
}

fn clamp01(value: f32) -> f32 {
    value.max(0.0).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys_case() -> LostItemCase {
        let item = ItemTemplate::new("keys")
            .with_attribute(VisualAttribute::Color("brass/silver glint".into()))
            .with_attribute(VisualAttribute::ContainerCue("black key pouch".into()))
            .likely_container("jacket pocket")
            .likely_surface("entry bowl")
            .alternate_appearance("only a metal edge visible under paper")
            .may_be_inside(true)
            .may_be_covered(true);
        LostItemCase::new(item)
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
            ))
            .with_zone(SearchZone::new(
                "couch",
                "couch cushions",
                ZoneKind::CouchOrChair,
                0.25,
                0.5,
                0.6,
                0.85,
            ))
    }

    #[test]
    fn template_variants_include_partial_and_container_cues() {
        let variants = template_variants(&keys_case().item);
        assert!(variants.iter().any(|v| v.contains("key pouch")));
        assert!(variants.iter().any(|v| v.contains("partial edges")));
        assert!(variants.iter().any(|v| v.contains("containment signs")));
    }

    #[test]
    fn last_context_and_normal_home_raise_score() {
        let case = keys_case();
        let entry = &case.zones[0];
        let bag = &case.zones[1];
        assert!(score_zone(entry, &case) > score_zone(bag, &case));
    }

    #[test]
    fn high_quality_prior_pass_lowers_priority() {
        let mut case = keys_case();
        case.history = SearchHistory::new().with_pass(SearchPass {
            zone_id: "entry".into(),
            template_used: "canonical keys".into(),
            method: "physical grid".into(),
            changed_angle: true,
            changed_lighting: true,
            physically_moved_objects: true,
            confidence: 0.9,
            found: false,
        });
        assert!(score_zone(&case.zones[0], &case) < 0.6);
    }

    #[test]
    fn low_quality_bag_scan_allows_physical_revisit() {
        let history = SearchHistory::new().with_pass(SearchPass::visual("bag", 0.4));
        assert!(revisit_allowed(
            "bag",
            &history,
            "empty bag onto staging surface"
        ));
    }

    #[test]
    fn identical_revisit_is_not_preferred() {
        let history = SearchHistory::new().with_pass(SearchPass {
            zone_id: "desk".into(),
            template_used: "canonical wallet".into(),
            method: "visual scan".into(),
            changed_angle: true,
            changed_lighting: true,
            physically_moved_objects: true,
            confidence: 0.95,
            found: false,
        });
        assert!(!revisit_allowed("desk", &history, "canonical wallet"));
    }

    #[test]
    fn planner_returns_explainable_steps() {
        let plan = SaccadaPlanner::new().plan(&keys_case());
        assert!(!plan.steps.is_empty());
        for step in &plan.steps {
            assert!(!step.rationale.is_empty());
            assert!(!step.visual_search_principle.is_empty());
        }
    }

    #[test]
    fn planner_next_three_moves_is_limited() {
        let plan = SaccadaPlanner::new().plan(&keys_case());
        assert!(plan.next_three_moves().len() <= 3);
    }

    #[test]
    fn cluttered_bag_gets_emptying_protocol() {
        let plan = SaccadaPlanner::new().plan(&keys_case());
        assert!(plan
            .steps
            .iter()
            .any(|s| s.action.to_lowercase().contains("empty")));
        assert!(plan
            .interventions
            .iter()
            .any(|s| s.action.to_lowercase().contains("staging")));
    }

    #[test]
    fn panic_loop_inserts_calm_step() {
        let mut case = keys_case();
        case.history = SearchHistory::new().panic_loop(true);
        let plan = SaccadaPlanner::new().plan(&case);
        assert_eq!(plan.steps[0].template_variant, "calm mode");
        assert_eq!(plan.primary_failure_mode, "panic loop / fatigue narrowing");
    }

    #[test]
    fn medication_case_escalates() {
        let case = LostItemCase::new(ItemTemplate::new("medication"))
            .urgency(SearchUrgency::Medication)
            .with_zone(SearchZone::new(
                "bath",
                "bathroom cabinet",
                ZoneKind::Drawer,
                0.6,
                0.4,
                0.7,
                0.3,
            ));
        let plan = SaccadaPlanner::new().plan(&case);
        assert!(plan
            .escalation
            .iter()
            .any(|s| s.action.contains("pharmacy")));
        assert!(plan.primary_failure_mode.contains("escalation"));
    }

    #[test]
    fn public_place_boundary_escalates_to_lost_property() {
        let mut case = keys_case();
        case.public_place_possible = true;
        let plan = SaccadaPlanner::new().plan(&case);
        assert!(plan
            .escalation
            .iter()
            .any(|s| s.action.contains("lost-property")));
    }

    #[test]
    fn dark_zone_generates_lighting_intervention() {
        let case = LostItemCase::new(ItemTemplate::new("glasses")).with_zone(SearchZone::new(
            "nightstand",
            "nightstand floor shadow",
            ZoneKind::Surface,
            0.5,
            0.3,
            0.2,
            0.4,
        ));
        let plan = SaccadaPlanner::new().plan(&case);
        assert!(plan
            .interventions
            .iter()
            .any(|s| s.action.contains("lighting")));
    }

    #[test]
    fn shared_space_generates_neutral_script() {
        let case = LostItemCase::new(ItemTemplate::new("remote")).with_zone(
            SearchZone::new(
                "living",
                "living room",
                ZoneKind::SharedSpace,
                0.5,
                0.4,
                0.7,
                0.2,
            )
            .shared_space(true),
        );
        let plan = SaccadaPlanner::new().plan(&case);
        assert!(plan
            .interventions
            .iter()
            .any(|s| s.action.contains("Have you seen")));
    }
}
