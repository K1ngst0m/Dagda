//! Opt-in rules for settlement, defeated enemies and skill MP costs.
//! No guest pointers, filesystem bindings, wall time or native modules.
use crate::Result;
use rhai::{Engine, Scope, AST};
use std::cell::RefCell;
use zakuro_aot::{AotExecContext, OverrideFn};

pub use super::hooks::REWARD_PC;
use super::hooks::*;
pub struct Rule {
    engine: Engine,
    program: AST,
    number: i64,
    disabled: bool,
}
impl Rule {
    pub fn new(source: &str) -> Result<Self> {
        if source.len() > 32768 {
            return Err("Logic script exceeds 32 KiB".into());
        }
        let mut engine = Engine::new();
        engine
            .set_max_operations(20_000)
            .set_max_call_levels(12)
            .set_max_array_size(256)
            .set_max_string_size(2048)
            .set_max_map_size(32)
            .set_max_expr_depths(32, 16)
            .disable_symbol("eval")
            .disable_symbol("print")
            .disable_symbol("debug");
        let program = engine.compile(source)?;
        Ok(Self {
            engine,
            program,
            number: 0,
            disabled: false,
        })
    }
    fn evaluate(
        &self,
        original: i32,
        extra: &str,
        value: i64,
        minimum: i64,
        maximum: i64,
    ) -> Option<i32> {
        let mut scope = Scope::new();
        scope
            .push_constant("original", i64::from(original))
            .push_constant(extra, value)
            .push_constant("minimum", minimum)
            .push_constant("maximum", maximum);
        let n = self
            .engine
            .eval_ast_with_scope::<i64>(&mut scope, &self.program)
            .ok()?;
        (minimum..=maximum).contains(&n).then_some(n as i32)
    }
    fn apply(&mut self, original: i32, kind: &str, maximum: i64) -> i32 {
        if self.disabled || original < 0 {
            return original;
        }
        self.number += 1;
        if let Some(v) = self.evaluate(original, kind, self.number, 0, maximum) {
            log::info!("{kind} #{}: {original} -> {v}", self.number);
            v
        } else {
            log::warn!("Disabling {kind} rule after invalid result");
            self.disabled = true;
            original
        }
    }
}
#[derive(Default)]
pub struct Rules {
    pub payout: Option<Rule>,
    pub experience: Option<Rule>,
    pub cost: Option<Rule>,
}
thread_local! {static RULES:RefCell<Rules>=RefCell::new(Rules::default());}
pub fn install(rules: Rules, hooks: &mut Vec<(u32, OverrideFn)>) {
    if rules.payout.is_some() {
        hooks.push((REWARD_PC, hook));
    }
    if rules.experience.is_some() {
        hooks.push((XP_PC, experience));
    }
    if rules.cost.is_some() {
        hooks.push((COST_PC, demon_cost));
        hooks.push((HERO_COST_PC, hero_cost));
    }
    RULES.with(|r| *r.borrow_mut() = rules);
}
// Calling this from the host UI never increments a counter or disables
// a rule. Invalid results fall back per skill, independently of view rate.
pub fn cost(skill: u16, original: i32) -> i32 {
    if original <= 0 {
        return original;
    }
    std::panic::catch_unwind(|| {
        RULES.with(|r| {
            r.borrow()
                .cost
                .as_ref()
                .and_then(|s| s.evaluate(original, "skill", i64::from(skill), 1, 999))
                .unwrap_or(original)
        })
    })
    .unwrap_or(original)
}
fn event(original: i32, payout: bool) -> i32 {
    std::panic::catch_unwind(|| {
        RULES.with(|r| {
            let mut rules = r.borrow_mut();
            if payout {
                rules
                    .payout
                    .as_mut()
                    .map_or(original, |r| r.apply(original, "settlement", 999_999_999))
            } else {
                rules
                    .experience
                    .as_mut()
                    .map_or(original, |r| r.apply(original, "defeat", 9_999_999))
            }
        })
    })
    .unwrap_or(original)
}
unsafe fn intercept(ec: *mut AotExecContext, body: *const u8, pc: u32) {
    use zakuro_aot::runtime::{mem_read32, mem_write32};
    let cpu = &mut (*ec).ctx;
    cpu.r[15] = pc;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let skill = cpu.r[if pc == COST_PC { COST_REGISTER } else { 0 }] as u16;
    let mut xp = None;
    if pc == XP_PC {
        let battle = mem_read32(cpu, BATTLE);
        if (0x100000..0x40000000).contains(&battle) && battle & 3 == 0 {
            let total = battle + XP_OFFSET;
            xp = Some((total, mem_read32(cpu, total)));
        }
    }
    if pc == REWARD_PC && cpu.r[14] == BATTLE_RETURN {
        let original = cpu.r[0];
        cpu.r[0] = event(original as i32, true) as u32;
        if let Some(offset) = RESULT_TOTAL {
            // IV stages the display total here. Its later deposit reads the same field.
            let ptr = cpu.r[4];
            if (0x08000000..0x10000000).contains(&ptr)
                && ptr & 3 == 0
                && mem_read32(cpu, ptr + offset) == original
            {
                mem_write32(cpu, ptr + offset, cpu.r[0]);
            }
        }
        if let Some(slot) = SETTLEMENT_COUNTER {
            (*ec).plugin_state.0[slot] = (*ec).plugin_state.0[slot].wrapping_add(1);
        }
    }
    let call: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    cpu.depth += 1;
    call(ec, body);
    let cpu = &mut (*ec).ctx;
    cpu.depth -= 1;
    if cpu.exit != recomp_abi::EXIT_NONE {
        return;
    }
    if let Some((at, before)) = xp {
        let after = mem_read32(cpu, at);
        if let Some(earned) = after
            .checked_sub(before)
            .filter(|n| *n > 0 && *n <= 9_999_999)
        {
            let award = event(earned as i32, false) as u32;
            if let Some(total) = before.checked_add(award).filter(|n| *n <= i32::MAX as u32) {
                mem_write32(cpu, at, total);
            }
        }
    } else if matches!(pc, COST_PC | HERO_COST_PC) {
        cpu.r[0] = cost(skill, cpu.r[0] as i32) as u32;
    }
}
macro_rules! entry {
    ($name:ident,$pc:expr) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            intercept(ec, body, $pc)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            intercept(ec, body, $pc)
        }
    };
}
entry!(hook, REWARD_PC);
entry!(experience, XP_PC);
entry!(demon_cost, COST_PC);
entry!(hero_cost, HERO_COST_PC);
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_rewards_preserve_original() {
        let mut f = Rule::new("if settlement == 1 { original + 25 } else { -1 }").unwrap();
        assert_eq!(f.apply(4, "settlement", 999_999_999), 29);
        assert_eq!(f.apply(7, "settlement", 999_999_999), 7);
        assert!(f.disabled);
        let mut slow = Rule::new("loop {}").unwrap();
        assert_eq!(slow.apply(11, "settlement", 999_999_999), 11);
    }

    #[test]
    fn view_evaluation_is_independent_of_script_events() {
        let rules = Rules {
            cost: Some(Rule::new("if skill == 10 { original - 2 } else { 0 }").unwrap()),
            experience: Some(Rule::new("original + defeat").unwrap()),
            ..Rules::default()
        };
        let mut hooks = vec![];
        install(rules, &mut hooks);
        assert_eq!(hooks.len(), 3);
        assert_eq!(event(5, false), 6);
        for _ in 0..32 {
            assert_eq!(cost(10, 5), 3);
            assert_eq!(cost(1, 7), 7);
        }
        assert_eq!(event(5, false), 7);
        install(Rules::default(), &mut vec![]);
        assert_eq!(cost(10, 5), 5);
    }
}
