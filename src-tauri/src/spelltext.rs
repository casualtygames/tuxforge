//! Fills in spell description templates ("Increases damage by $s1%.") with
//! the values for a talent rank, like the game's tooltips.
use std::collections::HashMap;

#[derive(Default)]
pub struct Effect {
    pub base: f64,
    /// Aura tick period in milliseconds.
    pub period: f64,
    pub radius: f64,
}
#[derive(Default)]
pub struct Spell {
    pub description: String,
    /// The buff or debuff text ($@spelltooltip).
    pub aura: String,
    pub effects: HashMap<u32, Effect>,
    /// Milliseconds; 0 for none.
    pub duration: f64,
    pub proc_chance: f64,
    /// Milliseconds between procs.
    pub proc_cooldown: f64,
    pub proc_charges: f64,
    pub stacks: f64,
}
/// Everything the templates can refer to.
pub struct Book<'a> {
    pub spells: &'a HashMap<u32, Spell>,
    /// Per (spell, effect index): the value at each rank, from 1.
    pub ranked: &'a HashMap<(u32, u32), Vec<f64>>,
}

fn number(v: f64) -> String {
    let v = (v * 100.0).round() / 100.0;
    if v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}
fn time(ms: f64) -> String {
    let s = ms / 1000.0;
    if s >= 120.0 && (s / 60.0).fract() == 0.0 {
        format!("{} min", number(s / 60.0))
    } else if s >= 3600.0 {
        format!("{} hrs", number(s / 3600.0))
    } else {
        format!("{} sec", number(s))
    }
}

impl Book<'_> {
    fn value(&self, spell: u32, effect: u32, rank: usize) -> Option<f64> {
        if let Some(v) = self.ranked.get(&(spell, effect)) {
            return v.get(rank.saturating_sub(1)).or(v.last()).copied();
        }
        Some(self.spells.get(&spell)?.effects.get(&effect)?.base)
    }
    /// One variable such as s1, o2, d, t1, h, n, u, a1 for `spell`.
    fn var(&self, spell: u32, code: char, index: u32, rank: usize) -> Option<f64> {
        let s = self.spells.get(&spell)?;
        let effect = index.saturating_sub(1);
        Some(match code {
            's' | 'm' | 'w' | 'b' => self.value(spell, effect, rank)?.abs(),
            'o' => {
                let e = s.effects.get(&effect)?;
                let ticks = if e.period > 0.0 { s.duration / e.period } else { 1.0 };
                (self.value(spell, effect, rank)? * ticks).abs()
            }
            't' => s.effects.get(&effect)?.period / 1000.0,
            'a' | 'A' => s.effects.get(&effect)?.radius,
            'h' => s.proc_chance,
            'n' => s.proc_charges,
            'u' => s.stacks,
            'x' => 1.0,
            _ => return None,
        })
    }
    /// The template for `spell` at `rank`, with variables filled in.
    pub fn describe(&self, spell: u32, rank: usize) -> Option<String> {
        let text = self.spells.get(&spell)?.description.clone();
        (!text.is_empty()).then(|| self.render(&text, spell, rank, 0))
    }
    fn render(&self, text: &str, spell: u32, rank: usize, depth: u8) -> String {
        let c: Vec<char> = text.chars().collect();
        let mut out = String::new();
        let mut last = 0.0;
        let mut i = 0;
        while i < c.len() {
            if c[i] != '$' {
                out.push(c[i]);
                i += 1;
                continue;
            }
            let token_start = i;
            i += 1;
            let Some(&head) = c.get(i) else { break };
            // ${expression}
            if head == '{' {
                let end = c[i..].iter().position(|x| *x == '}').map_or(c.len(), |p| i + p);
                let inner: String = c[i + 1..end.min(c.len())].iter().collect();
                let filled = self.render(&inner, spell, rank, depth + 1);
                // Optional ".N" precision after the closing brace.
                let mut j = end + 1;
                let mut places = None;
                if c.get(j) == Some(&'.') && c.get(j + 1).is_some_and(|d| d.is_ascii_digit()) {
                    places = c[j + 1].to_digit(10);
                    j += 2;
                }
                match eval(&filled) {
                    Some(v) => {
                        last = v;
                        out.push_str(&match places {
                            Some(p) => format!("{:.*}", p as usize, v),
                            None => number(v),
                        });
                    }
                    None => out.push_str(&filled),
                }
                i = j;
                continue;
            }
            // $?condition[if][else]: conditions need the character, so show
            // the last branch, the baseline text.
            if head == '?' {
                let mut j = i;
                let mut branches = vec![];
                while j < c.len() {
                    if c[j] == '[' {
                        let mut level = 0;
                        let start = j + 1;
                        while j < c.len() {
                            match c[j] {
                                '[' => level += 1,
                                ']' => {
                                    level -= 1;
                                    if level == 0 {
                                        break;
                                    }
                                }
                                _ => {}
                            }
                            j += 1;
                        }
                        branches.push(c[start..j.min(c.len())].iter().collect::<String>());
                        j += 1;
                        if c.get(j) != Some(&'[') && c.get(j) != Some(&'?') {
                            // Another condition may follow with '?'.
                            if !(c.get(j) == Some(&'$') && c.get(j + 1) == Some(&'?')) {
                                break;
                            }
                        }
                    } else {
                        j += 1;
                    }
                }
                if let Some(b) = branches.last() {
                    out.push_str(&self.render(b, spell, rank, depth + 1));
                }
                i = j;
                continue;
            }
            // $lsingular:plural; and $gmale:female;
            if head == 'l' || head == 'L' || head == 'g' || head == 'G' {
                let end = c[i..].iter().position(|x| *x == ';').map_or(c.len(), |p| i + p);
                let body: String = c[i + 1..end.min(c.len())].iter().collect();
                let (one, many) = body.split_once(':').unwrap_or((&body, &body));
                out.push_str(if head.eq_ignore_ascii_case(&'g') || last == 1.0 { one } else { many });
                i = end + 1;
                continue;
            }
            // $/N;var and $*N;var
            let mut factor = 1.0;
            if head == '/' || head == '*' {
                let end = c[i..].iter().position(|x| *x == ';').map_or(c.len(), |p| i + p);
                let n: f64 = c[i + 1..end.min(c.len())].iter().collect::<String>().parse().unwrap_or(1.0);
                factor = if head == '/' { 1.0 / n.max(f64::MIN_POSITIVE) } else { n };
                i = end + 1;
            }
            // Optional spell ID, then a variable letter and index.
            let digits: String = c[i..].iter().take_while(|x| x.is_ascii_digit()).collect();
            let target = digits.parse().unwrap_or(spell);
            i += digits.len();
            // $@spelldesc12345 and friends.
            if c.get(i) == Some(&'@') {
                let word: String = c[i + 1..].iter().take_while(|x| x.is_ascii_alphabetic()).collect();
                i += 1 + word.len();
                let id: String = c[i..].iter().take_while(|x| x.is_ascii_digit()).collect();
                i += id.len();
                let found = id.parse().ok().and_then(|id: u32| Some((id, self.spells.get(&id)?)));
                if let (Some((id, s)), true) = (found, depth < 2) {
                    let text = if word.eq_ignore_ascii_case("spelldesc") { &s.description } else { &s.aura };
                    out.push_str(&self.render(text, id, 1, depth + 1));
                }
                continue;
            }
            // Named values: $proccooldown, and character stats, which are
            // shown by name since the planner has no character.
            let word: String = c[i..].iter().take_while(|x| x.is_ascii_alphabetic()).collect();
            let named = match word.to_ascii_lowercase().as_str() {
                "proccooldown" => Some(number(self.spells.get(&target).map_or(0.0, |s| s.proc_cooldown) / 1000.0)),
                "rap" => Some("Ranged Attack Power".into()),
                "ap" => Some("Attack Power".into()),
                "sp" | "spa" | "spfi" | "spfr" | "spn" | "sps" | "sph" => Some("Spell Power".into()),
                "mhp" | "maxhealth" => Some("maximum health".into()),
                "pl" | "lvl" => Some("your level".into()),
                _ => None,
            };
            if let Some(text) = named {
                out.push_str(&text);
                i += word.len();
                continue;
            }
            let Some(&code) = c.get(i) else { break };
            i += 1;
            let index: String = c[i..].iter().take_while(|x| x.is_ascii_digit()).collect();
            i += index.len();
            let index = index.parse().unwrap_or(1);
            let own_rank = if target == spell { rank } else { 1 };
            let value = if code == 'd' || code == 'D' {
                self.spells.get(&target).map(|s| s.duration)
            } else {
                self.var(target, code.to_ascii_lowercase(), index, own_rank)
            };
            match value {
                Some(v) if code == 'd' || code == 'D' => {
                    last = v / 1000.0;
                    out.push_str(&time(v));
                }
                Some(v) => {
                    let v = v * factor;
                    last = v;
                    out.push_str(&number(v));
                }
                // Something the planner can't know (character stats and
                // the like): leave it as written.
                None => out.extend(&c[token_start..i]),
            }
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

/// Evaluates + - * / and parentheses over numbers.
fn eval(s: &str) -> Option<f64> {
    fn expr(t: &[char], i: &mut usize) -> Option<f64> {
        let mut v = term(t, i)?;
        while let Some(op) = t.get(*i).filter(|c| **c == '+' || **c == '-').copied() {
            *i += 1;
            let r = term(t, i)?;
            v = if op == '+' { v + r } else { v - r };
        }
        Some(v)
    }
    fn term(t: &[char], i: &mut usize) -> Option<f64> {
        let mut v = atom(t, i)?;
        while let Some(op) = t.get(*i).filter(|c| **c == '*' || **c == '/').copied() {
            *i += 1;
            let r = atom(t, i)?;
            v = if op == '*' { v * r } else { v / r };
        }
        Some(v)
    }
    fn atom(t: &[char], i: &mut usize) -> Option<f64> {
        match t.get(*i)? {
            '(' => {
                *i += 1;
                let v = expr(t, i)?;
                (t.get(*i) == Some(&')')).then(|| *i += 1)?;
                Some(v)
            }
            '-' => {
                *i += 1;
                Some(-atom(t, i)?)
            }
            _ => {
                let start = *i;
                while t.get(*i).is_some_and(|c| c.is_ascii_digit() || *c == '.') {
                    *i += 1;
                }
                t[start..*i].iter().collect::<String>().parse().ok()
            }
        }
    }
    let t: Vec<char> = s.chars().filter(|c| !c.is_whitespace()).collect();
    let mut i = 0;
    let v = expr(&t, &mut i)?;
    (i == t.len() && v.is_finite()).then_some(v)
}

#[test]
fn templates() {
    let mut spells = HashMap::new();
    let mut s = Spell {
        description: "Increases damage by $s1% for $d. Costs $/10;s2 Rage. ${$s1*2}% total over $t3 sec, $o3 total. $lpoint:points;".into(),
        duration: 12000.0,
        ..Default::default()
    };
    s.effects.insert(0, Effect { base: 5.0, ..Default::default() });
    s.effects.insert(1, Effect { base: -30.0, ..Default::default() });
    s.effects.insert(2, Effect { base: 10.0, period: 3000.0, ..Default::default() });
    spells.insert(1, s);
    spells.insert(2, Spell { description: "Rank text $?s3[with][without] it.".into(), ..Default::default() });
    let ranked = HashMap::from([((1, 0), vec![5.0, 10.0, 15.0])]);
    let book = Book { spells: &spells, ranked: &ranked };
    assert_eq!(
        book.describe(1, 2).unwrap(),
        "Increases damage by 10% for 12 sec. Costs 3 Rage. 20% total over 3 sec, 40 total. points"
    );
    assert_eq!(book.describe(2, 1).unwrap(), "Rank text without it.");
    assert_eq!(eval("2*(3+4)/7"), Some(2.0));
}
