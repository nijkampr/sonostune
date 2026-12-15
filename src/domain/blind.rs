//! Blind A/B: which of two values was A in each round, and what the answers add up to. No speaker in here.

use super::tracklist::shuffle;
use super::Value;

/// The fewest and the most rounds. Five is the fewest where all the votes one way (1 in 32 for a named side, 1 in 16 for either) is more than luck: with three or
/// four rounds, even every vote the same way happens by chance too often to name a preference. Ten is as long as anyone keeps
/// listening.
pub const MIN_ROUNDS: usize = 5;
pub const MAX_ROUNDS: usize = 10;
pub const DEFAULT_ROUNDS: usize = 5;

/// What the person hears as "A" or "B". Which value is behind each changes from round to round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Label {
    A,
    B,
}

/// What the person said about a round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Prefer(Label),
    /// They could not hear a difference.
    Same,
}

/// For each round: is A the second value? Half the rounds each way (one more for "first is A" when the count
/// is odd), in an order that follows the seed, so the same seed gives the same test.
pub fn plan(rounds: usize, seed: u64) -> Vec<bool> {
    let mut order: Vec<bool> = (0..rounds).map(|i| i < rounds / 2).collect();
    shuffle(&mut order, seed);
    order
}

/// One round once it is over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Round {
    pub a: Value,
    pub b: Value,
    pub answer: Answer,
}

impl Round {
    /// The value the person preferred; none when they heard no difference.
    pub fn preferred(&self) -> Option<Value> {
        match self.answer {
            Answer::Prefer(Label::A) => Some(self.a),
            Answer::Prefer(Label::B) => Some(self.b),
            Answer::Same => None,
        }
    }
}

/// Which of the two values won.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    First,
    Second,
}

/// How the rounds ended up: votes for each value, and the rounds with no difference.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub first: usize,
    pub second: usize,
    pub same: usize,
}

impl Tally {
    pub fn of(rounds: &[Round], first: Value) -> Tally {
        let mut t = Tally::default();
        for r in rounds {
            match r.preferred() {
                Some(v) if v == first => t.first += 1,
                Some(_) => t.second += 1,
                None => t.same += 1,
            }
        }
        t
    }

    /// The votes that were for one value or the other (not the rounds with no difference).
    pub fn votes(&self) -> usize {
        self.first + self.second
    }

    /// Could the lead be luck? Five rounds all one way is rare when each answer is a coin toss (1 in 32 for the side that leads, 1 in 16 for either side; the rule asks about the side that leads); three of five, or
    /// all of three, is not. A tie has no lead, so nothing to explain by luck.
    pub fn could_be_luck(&self) -> bool {
        self.winner().is_some() && !super::chance::beyond_luck(self.votes(), self.first.max(self.second), 0.5)
    }

    /// The value with more votes. A tie, or nothing but "no difference", has no winner.
    pub fn winner(&self) -> Option<Which> {
        match self.first.cmp(&self.second) {
            std::cmp::Ordering::Greater => Some(Which::First),
            std::cmp::Ordering::Less => Some(Which::Second),
            std::cmp::Ordering::Equal => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_plan_is_balanced_and_follows_the_seed() {
        for rounds in MIN_ROUNDS..=MAX_ROUNDS {
            for seed in 0..20 {
                let p = plan(rounds, seed);
                assert_eq!(p.len(), rounds);
                let second_is_a = p.iter().filter(|&&x| x).count();
                assert_eq!(second_is_a, rounds / 2, "{rounds} rounds, seed {seed}");
                assert_eq!(p, plan(rounds, seed), "the same seed gives the same plan");
            }
        }
        let plans: std::collections::HashSet<Vec<bool>> = (0..40).map(|s| plan(8, s)).collect();
        assert!(plans.len() > 5, "other seeds give other orders");
    }

    fn round(a: i64, b: i64, answer: Answer) -> Round {
        Round { a: Value::Level(a), b: Value::Level(b), answer }
    }

    #[test]
    fn the_tally_counts_votes_for_the_values_not_for_the_letters() {
        let rounds = [
            round(0, 4, Answer::Prefer(Label::A)),
            round(4, 0, Answer::Prefer(Label::A)),
            round(0, 4, Answer::Prefer(Label::B)),
            round(4, 0, Answer::Same),
        ];
        let t = Tally::of(&rounds, Value::Level(0));
        assert_eq!(t, Tally { first: 1, second: 2, same: 1 });
        assert_eq!(t.winner(), Some(Which::Second));
        assert_eq!(rounds[1].preferred(), Some(Value::Level(4)));
        assert_eq!(rounds[3].preferred(), None);
    }

    #[test]
    fn a_lead_is_more_than_luck_only_when_a_coin_toss_would_rarely_give_it() {
        let t = |first, second, same| Tally { first, second, same };
        assert!(t(3, 2, 0).could_be_luck(), "3 of 5");
        assert!(t(4, 1, 0).could_be_luck(), "4 of 5");
        assert!(!t(5, 0, 0).could_be_luck(), "5 of 5 hardly");
        assert!(!t(0, 5, 0).could_be_luck(), "either side");
        assert!(t(3, 0, 0).could_be_luck(), "3 of 3 is only 1 in 8");
        assert!(t(4, 0, 1).could_be_luck(), "4 of 4 with a round with no difference: 1 in 16");
        assert!(!t(6, 0, 0).could_be_luck());
        assert!(!t(9, 1, 0).could_be_luck(), "9 of 10");
        assert!(t(8, 2, 0).could_be_luck(), "8 of 10");
        assert!(!t(2, 2, 1).could_be_luck(), "a tie has no lead");
        assert_eq!(t(2, 2, 1).votes(), 4);
    }

    #[test]
    fn a_tie_and_an_all_same_run_have_no_winner() {
        let tie = [round(0, 4, Answer::Prefer(Label::A)), round(0, 4, Answer::Prefer(Label::B))];
        assert_eq!(Tally::of(&tie, Value::Level(0)).winner(), None);
        let same = [round(0, 4, Answer::Same); 3];
        assert_eq!(Tally::of(&same, Value::Level(0)), Tally { first: 0, second: 0, same: 3 });
        assert_eq!(Tally::of(&same, Value::Level(0)).winner(), None);
        assert_eq!(Tally::of(&[], Value::Level(0)).winner(), None);
    }
}
