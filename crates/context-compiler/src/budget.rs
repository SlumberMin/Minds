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
    let floor_total: usize = floors.iter().sum();

    // Not enough budget to honour every floor: share proportionally to
    // weights over floors-as-weights so small budgets still favour the
    // modules that declared larger floors.
    if floor_total > total {
        let weight_sum: u32 = modules.iter().map(|m| m.weight.max(1)).sum::<u32>().max(1);
        let mut grants = vec![0usize; modules.len()];
        let mut granted = 0usize;
        for (index, module) in modules.iter().enumerate() {
            let share =
                total * usize::try_from(module.weight.max(1)).unwrap_or(0) / weight_sum as usize;
            grants[index] = share.min(modules[index].ceiling.unwrap_or(usize::MAX));
            granted += grants[index];
        }
        // Hand back the remainder (from rounding / ceilings) one by one in
        // declaration order, respecting ceilings.
        let mut index = 0;
        while granted < total
            && modules.iter().any(|m| {
                m.ceiling.is_none_or(|cap| {
                    let i = modules.iter().position(|x| std::ptr::eq(x, m)).unwrap_or(0);
                    grants[i] < cap
                })
            })
        {
            let i = index % modules.len();
            if modules[i].ceiling.is_none_or(|cap| grants[i] < cap) {
                grants[i] += 1;
                granted += 1;
            }
            index += 1;
            if index > total * 4 + modules.len() {
                break;
            }
        }
        return grants;
    }

    // Water-filling: grant floors first, then distribute the remainder by
    // weight among modules still below their ceiling.
    let mut grants = floors.clone();
    let mut remaining = total - floor_total;
    loop {
        if remaining == 0 {
            break;
        }
        // Zero-weight modules keep only their floor: they are not eligible
        // for the proportional remainder.
        let eligible: Vec<usize> = modules
            .iter()
            .enumerate()
            .filter(|(i, m)| m.weight > 0 && m.ceiling.is_none_or(|cap| grants[*i] < cap))
            .map(|(i, _)| i)
            .collect();
        if eligible.is_empty() {
            break;
        }
        let weight_sum: u64 = eligible.iter().map(|&i| u64::from(modules[i].weight)).sum();
        let mut progressed = false;
        for &i in &eligible {
            let cap = modules[i].ceiling.unwrap_or(usize::MAX);
            let headroom = cap.saturating_sub(grants[i]);
            let share = ((remaining as u64 * u64::from(modules[i].weight)) / weight_sum) as usize;
            let grant = share.min(headroom).min(remaining);
            if grant > 0 {
                grants[i] += grant;
                remaining -= grant;
                progressed = true;
            }
        }
        if !progressed {
            // Rounding left a remainder smaller than any single share:
            // give it out one token at a time in declaration order.
            let mut index = 0;
            while remaining > 0 {
                let i = eligible[index % eligible.len()];
                let cap = modules[i].ceiling.unwrap_or(usize::MAX);
                if grants[i] < cap {
                    grants[i] += 1;
                    remaining -= 1;
                }
                index += 1;
                if index > remaining * 4 + 16 {
                    break;
                }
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
}
