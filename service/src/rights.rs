//! Who sees which contract of a project. The client and the adjudicators see all; a contractor his own
//! contract and those directly below; a certifier those he certifies. Nothing about the others.

use std::collections::{BTreeMap, BTreeSet};

/// One contract with the companies on it, as far as they are known.
#[derive(Clone, Debug, Default)]
pub struct Seat {
    pub parent: Option<u32>,
    pub payee: Option<String>,
    pub certifier: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sight {
    /// Everything, as client or adjudicator.
    pub all: bool,
    pub lots: BTreeSet<u32>,
    /// Contracts whose files may be read.
    pub files: BTreeSet<u32>,
}

/// `cases` are the contracts with an open or past case: the only ones whose files adjudicators read.
pub fn sight(company: &str, roles: &[String], seats: &BTreeMap<u32, Seat>, cases: &BTreeSet<u32>) -> Sight {
    let has = |role: &str| roles.iter().any(|r| r == role);
    let client = has("client");
    let adjudicator = has("adjudicator");
    let is = |who: &Option<String>| who.as_deref() == Some(company);
    let mut sight = Sight { all: client || adjudicator, ..Sight::default() };
    for (id, seat) in seats {
        let below_mine = seat.parent.and_then(|p| seats.get(&p)).is_some_and(|p| is(&p.payee));
        let mine = is(&seat.payee) || below_mine || is(&seat.certifier);
        if sight.all || mine {
            sight.lots.insert(*id);
        }
        if client || mine || (adjudicator && cases.contains(id)) {
            sight.files.insert(*id);
        }
    }
    sight
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seats() -> BTreeMap<u32, Seat> {
        let seat = |parent, payee: &str| Seat {
            parent,
            payee: Some(payee.into()),
            certifier: Some(if parent.is_some() { "eng2" } else { "eng" }.into()),
        };
        // main contractor, two subcontractors, and one below the first of them
        BTreeMap::from([
            (1, seat(None, "main")),
            (2, seat(Some(1), "electric")),
            (3, seat(Some(1), "plumber")),
            (4, seat(Some(2), "cables")),
        ])
    }

    fn see(company: &str, role: &str) -> Sight {
        sight(company, &[role.to_string()], &seats(), &BTreeSet::from([3]))
    }

    #[test]
    fn siblings_and_the_contract_above_stay_hidden() {
        assert_eq!(see("main", "contractor").lots, BTreeSet::from([1, 2, 3]));
        assert_eq!(see("electric", "contractor").lots, BTreeSet::from([2, 4]));
        assert_eq!(see("plumber", "contractor").lots, BTreeSet::from([3]));
        assert_eq!(see("cables", "contractor").lots, BTreeSet::from([4]));
        assert_eq!(see("eng", "certifier").lots, BTreeSet::from([1]));
        assert_eq!(see("stranger", "contractor"), Sight::default());
    }

    #[test]
    fn an_adjudicator_sees_all_but_reads_files_only_where_there_is_a_case() {
        let judge = see("judge", "adjudicator");
        assert_eq!(judge.lots.len(), 4);
        assert_eq!(judge.files, BTreeSet::from([3]));
        assert_eq!(see("client", "client").files.len(), 4);
    }
}
