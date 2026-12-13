//! Per-module token budget allocation (roadmap Phase 2).
//!
//! The compiler used to take one flat budget plus ad-hoc per-layer caps at
//! the call site (`BUDGET / 2` here, `BUDGET * 3 / 4` there). Allocation is
//! now a named policy in one place: each module declares a weight and an
//! optional floor/ceiling, and `allocate` splits the total budget across
//! them proportionally without ever overrunning it.
//!
//! The allocator guarantees:
//! - the sum of granted shares never exceeds the total budget;
//! - a module's floor is honoured when the total budget can cover all
//!   floors; when it cannot, floors are scaled down proportionally and the
//!   guarantee degenerates to the total budget;
//! - a ceiling caps a module even when its proportional share is larger,
//!   and the surplus is redistributed to uncapped modules.

use crate::estimate_tokens;

/// One module's claim on the shared budget.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleBudget {
    /// Stable module name, e.g. `repo-map` or `memory:project`.
    pub name: String,
    /// Relative weight for proportional splitting (0 = gets only its floor).
    pub weight: u32,
    /// Minimum tokens to grant when the total budget allows it.
    pub floor: usize,
    /// Maximum tokens regardless of weight. `None` = unbounded.
    pub ceiling: Option<usize>,
}

impl ModuleBudget {
    pub fn new(name: impl Into<String>, weight: u32) -> Self {
        Self {
            name: name.into(),
            weight,
            floor: 0,
            ceiling: None,
        }
    }

    pub fn with_floor(mut self, floor: usize) -> Self {
        self.floor = floor;
        self
    }

    pub fn with_ceiling(mut self, ceiling: usize) -> Self {
        self.ceiling = Some(ceiling);
        self
    }
}

/// The default allocation for the L5 injection path: repo map and project
/// memory carry the task, global memory tops up what is left.
pub fn default_modules() -> Vec<ModuleBudget> {
    vec![
        ModuleBudget::new("repo-map", 45)
            .with_floor(120)
            .with_ceiling(600),
        ModuleBudget::new("memory:project", 40)
            .with_floor(100)
            .with_ceiling(500),
        ModuleBudget::new("memory:global", 15).with_floor(40),
    ]
}

/// Split `total` across `modules` in declaration order.
///
/// Returns one grant per module, in the same order. The grants always sum
/// to at most `total`.
pub fn allocate(total: usize, modules: &[ModuleBudget]) -> Vec<usize> {
    if modules.is_empty() || total == 0 {
        return vec![0; modules.len()];
    }

    let floors: Vec<usize> = modules
        .iter()
        .map(|m| m.ceiling.map_or(m.floor, |cap| m.floor.min(cap)))
        .collect();
    // Wider intermediates also cover usize::MAX budgets and u32::MAX weights.
    let floor_total: u128 = floors.iter().map(|&floor| floor as u128).sum();
    if floor_total > total as u128 {
        // Scale the actual floors. A module with no floor cannot crowd out
        // a pinned module while even its minimum allocation is unaffordable.
        let mut grants: Vec<_> = floors
            .iter()
            .map(|&floor| (total as u128 * floor as u128 / floor_total) as usize)
            .collect();
        let mut leftover = total - grants.iter().sum::<usize>();
        for (grant, floor) in grants.iter_mut().zip(floors) {
            if leftover > 0 && *grant < floor {
                *grant += 1;
                leftover -= 1;
            }
        }
        return grants;
    }

    let mut grants = floors;
    let mut remaining = total - floor_total as usize;
    while remaining > 0 {
        let eligible = |i: usize| {
            let m = &modules[i];
            m.weight > 0 && m.ceiling.is_none_or(|cap| grants[i] < cap)
        };
        let indices: Vec<_> = (0..modules.len()).filter(|&i| eligible(i)).collect();
        if indices.is_empty() {
            break;
        }
        let weights: u128 = indices.iter().map(|&i| u128::from(modules[i].weight)).sum();
        // Every share in one round uses the same pool. Reducing the pool
        // between modules would bias allocation toward the first layer.
        let pool = remaining;
        let mut capped = false;
        for &i in &indices {
            let m = &modules[i];
            let share = (pool as u128 * u128::from(m.weight) / weights) as usize;
            let headroom = m.ceiling.unwrap_or(usize::MAX) - grants[i];
            let amount = share.min(headroom);
            grants[i] += amount;
            remaining -= amount;
            capped |= amount == headroom;
        }
        if !capped {
            // Only rounding remains, less than one token per eligible module.
            for &i in indices.iter().take(remaining) {
                grants[i] += 1;
            }
            break;
        }
    }
    grants
}

/// Estimate how many tokens `text` costs, using the same rule the compiler
/// uses, so budget decisions and compilation agree with each other.
pub fn cost_of(text: &str) -> usize {
    estimate_tokens(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_exceeds_total() {
        let modules = default_modules();
        for total in [0usize, 10, 50, 100, 259, 260, 261, 800, 8000] {
            let grants = allocate(total, &modules);
            assert_eq!(grants.len(), modules.len());
            let used: usize = grants.iter().sum();
            assert!(used <= total, "total {total}: granted {used}");
            for (grant, module) in grants.iter().zip(&modules) {
                if let Some(cap) = module.ceiling {
                    assert!(*grant <= cap, "{} exceeds ceiling", module.name);
                }
            }
        }
    }

    #[test]
    fn floors_are_honoured_when_budget_allows() {
        let modules = default_modules();
        let grants = allocate(800, &modules);
        assert!(grants[0] >= 120, "repo-map floor: {}", grants[0]);
        assert!(grants[1] >= 100, "project floor: {}", grants[1]);
        assert!(grants[2] >= 40, "global floor: {}", grants[2]);
    }

    #[test]
    fn ceilings_redirect_surplus() {
        let modules = vec![
            ModuleBudget::new("a", 90).with_ceiling(100),
            ModuleBudget::new("b", 10),
        ];
        let grants = allocate(1000, &modules);
        assert_eq!(grants[0], 100);
        assert_eq!(grants[1], 900);
    }

    #[test]
    fn tiny_budget_scales_down_instead_of_overrunning() {
        let modules = default_modules();
        let grants = allocate(60, &modules);
        assert!(grants.iter().sum::<usize>() <= 60);
        assert!(grants[0] > 0);
    }

    #[test]
    fn zero_weight_module_gets_only_its_floor() {
        let modules = vec![
            ModuleBudget::new("pinned", 0).with_floor(50),
            ModuleBudget::new("rest", 100),
        ];
        let grants = allocate(500, &modules);
        assert_eq!(grants[0], 50);
        assert_eq!(grants[1], 450);
    }

    #[test]
    fn proportional_grants_use_the_same_pool_and_scale_floors() {
        assert_eq!(allocate(800, &default_modules()), [363, 316, 121]);
        let modules = [
            ModuleBudget::new("pinned", 0).with_floor(60),
            ModuleBudget::new("small", 1).with_floor(20),
            ModuleBudget::new("optional", 100),
        ];
        assert_eq!(allocate(40, &modules), [30, 10, 0]);
    }

    #[test]
    fn extreme_grants_cannot_wrap() {
        let mut modules = [
            ModuleBudget::new("a", u32::MAX),
            ModuleBudget::new("b", u32::MAX),
        ];
        let expected = [usize::MAX.div_ceil(2), usize::MAX / 2];
        assert_eq!(allocate(usize::MAX, &modules), expected);
        for module in &mut modules {
            module.floor = usize::MAX;
        }
        assert_eq!(allocate(usize::MAX, &modules), expected);
    }
}
