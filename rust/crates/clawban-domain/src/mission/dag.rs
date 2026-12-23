//! The order of a plan's stages: what each builds on, cycles, and the waves that can run side by side.

use std::collections::{BTreeMap, BTreeSet};

use super::plan::{MissionStage, stage_tag};

/// Stages that can start together, by index: every stage's dependencies are in earlier waves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wave {
    /// Counted from 1.
    pub number: usize,
    pub stages: Vec<usize>,
}

/// The stages named by `stage`'s own dependencies, in order. `None` for a plan from before there were any.
fn named(stages: &[MissionStage], stage: usize) -> Option<Vec<usize>> {
    let deps = stages.get(stage)?.deps.as_ref()?;
    let all: BTreeSet<usize> = deps
        .iter()
        .filter_map(|id| stages.iter().position(|s| s.id == *id))
        .filter(|i| *i != stage)
        .collect();
    Some(all.into_iter().collect())
}

/// Every stage that has to be merged before this one may start.
pub fn prerequisites(stages: &[MissionStage], stage: usize) -> Vec<usize> {
    if stage >= stages.len() {
        return Vec::new();
    }
    named(stages, stage).unwrap_or_else(|| (0..stage).collect())
}

/// The stages it directly builds on: its dependencies, or the one before it in a plan without any.
pub fn direct_prerequisites(stages: &[MissionStage], stage: usize) -> Vec<usize> {
    if stage >= stages.len() {
        return Vec::new();
    }
    named(stages, stage).unwrap_or_else(|| stage.checked_sub(1).into_iter().collect())
}

/// The stages that directly build on `stage`.
pub fn dependents(stages: &[MissionStage], stage: usize) -> Vec<usize> {
    (0..stages.len())
        .filter(|k| direct_prerequisites(stages, *k).contains(&stage))
        .collect()
}

/// The tags of the dependencies the plan gives a stage: empty when it gives none.
pub fn dependency_tags(stages: &[MissionStage], stage: usize) -> Vec<String> {
    named(stages, stage)
        .unwrap_or_default()
        .into_iter()
        .map(stage_tag)
        .collect()
}

/// The wave of each stage, counted from 1. Damaged data with a cycle in it still gets numbers.
pub fn wave_numbers(stages: &[MissionStage]) -> Vec<usize> {
    let before: Vec<Vec<usize>> = (0..stages.len())
        .map(|i| direct_prerequisites(stages, i))
        .collect();
    let mut waves: Vec<Option<usize>> = vec![None; stages.len()];
    for i in 0..stages.len() {
        number(i, &before, &mut waves, &mut Vec::new());
    }
    waves.into_iter().map(|w| w.unwrap_or(1)).collect()
}

fn number(
    i: usize,
    before: &[Vec<usize>],
    waves: &mut [Option<usize>],
    path: &mut Vec<usize>,
) -> usize {
    if let Some(wave) = waves[i] {
        return wave;
    }
    if path.contains(&i) {
        return 1;
    }
    path.push(i);
    let last = before[i]
        .iter()
        .map(|p| number(*p, before, waves, path))
        .max();
    path.pop();
    let wave = last.map_or(1, |w| w + 1);
    waves[i] = Some(wave);
    wave
}

/// The stages grouped by wave, first wave first.
pub fn waves(stages: &[MissionStage]) -> Vec<Wave> {
    let mut groups: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (i, wave) in wave_numbers(stages).into_iter().enumerate() {
        groups.entry(wave).or_default().push(i);
    }
    groups
        .into_iter()
        .map(|(number, stages)| Wave { number, stages })
        .collect()
}

/// Some wave has more than one stage.
pub fn has_parallel_waves(stages: &[MissionStage]) -> bool {
    waves(stages).iter().any(|w| w.stages.len() > 1)
}

/// The plan says something about order, files or size.
pub fn has_metadata(stages: &[MissionStage]) -> bool {
    stages
        .iter()
        .any(|s| s.deps.is_some() || !s.scopes().is_empty() || s.size.is_some())
}

/// The cycles in a graph of stages, each as the path around it, back to where it began.
pub(super) fn cycles(before: &[Vec<usize>]) -> Vec<Vec<usize>> {
    let mut search = Search {
        before,
        path: Vec::new(),
        finished: BTreeSet::new(),
        found: Vec::new(),
    };
    for i in 0..before.len() {
        search.visit(i);
    }
    search.found
}

struct Search<'g> {
    before: &'g [Vec<usize>],
    path: Vec<usize>,
    finished: BTreeSet<usize>,
    found: Vec<Vec<usize>>,
}

impl Search<'_> {
    fn visit(&mut self, stage: usize) {
        if self.finished.contains(&stage) {
            return;
        }
        if let Some(start) = self.path.iter().position(|s| *s == stage) {
            let mut cycle = self.path[start..].to_vec();
            cycle.push(stage);
            if !self.found.contains(&cycle) {
                self.found.push(cycle);
            }
            return;
        }
        self.path.push(stage);
        for next in &self.before[stage] {
            self.visit(*next);
        }
        self.path.pop();
        self.finished.insert(stage);
    }
}

/// Every stage each stage builds on, directly or not.
pub(super) fn ancestors(before: &[Vec<usize>]) -> Vec<BTreeSet<usize>> {
    before
        .iter()
        .map(|direct| {
            let mut all = BTreeSet::new();
            let mut queue = direct.clone();
            while let Some(stage) = queue.pop() {
                if all.insert(stage) {
                    queue.extend(&before[stage]);
                }
            }
            all
        })
        .collect()
}
