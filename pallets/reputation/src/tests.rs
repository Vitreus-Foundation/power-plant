use crate::{
    mock::*, AccountReputation, Error, Event, Reputation, ReputationInterface, ReputationPoint,
    ReputationRecord, ReputationTier, ReputationViewFunction, RANKS_PER_TIER,
    REPUTATION_POINTS_PER_BLOCK,
};
use frame_support::{assert_noop, assert_ok, view_functions::ViewFunction};
use parity_scale_codec::{Decode, Encode};
use rstest::rstest;
use ReputationTier::*;

#[test]
fn force_set_points_sets_record() {
    new_test_ext().execute_with(|| {
        let block_number = 27;
        System::set_block_number(block_number);
        let points = 42.into();
        let account = user();
        assert_ok!(ReputationPallet::force_set_points(RuntimeOrigin::root(), account, points));
        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: points.into(), updated: block_number })
        );
        System::assert_last_event(Event::ReputationSetForcibly { account, points }.into());
    });
}

#[test]
fn increase_points_adds_to_existing_record() {
    new_test_ext().execute_with(|| {
        let created = 1;
        System::set_block_number(created);
        let points = 42.into();
        let account = user();

        assert_noop!(
            ReputationPallet::increase_points(RuntimeOrigin::root(), account, points),
            Error::<Test>::AccountNotFound
        );

        assert!(ReputationPallet::create_record(&account));

        let block_number = 27;
        System::set_block_number(block_number);

        assert_ok!(ReputationPallet::increase_points(RuntimeOrigin::root(), account, points));

        let new_points = *points + (block_number - created) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: new_points.into(), updated: block_number })
        );
    });
}

#[test]
fn increase_creating_creates_record_at_current_block() {
    new_test_ext().execute_with(|| {
        let created = 10;
        System::set_block_number(created);
        let points = 42.into();
        let account = user();
        assert_eq!(AccountReputation::<Test>::get(account), None);

        ReputationPallet::increase_creating(&account, points);

        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: points.into(), updated: created })
        );

        let block_number = 27;
        System::set_block_number(block_number);

        let new_points = *points + (block_number - created) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(
            <ReputationPallet as ReputationInterface<u64>>::reputation(&account),
            new_points.into()
        );
    });
}

#[test]
fn increase_creating_adds_to_existing_record() {
    new_test_ext().execute_with(|| {
        let created = 1;
        System::set_block_number(created);
        let points = 42.into();
        let account = user();
        assert!(ReputationPallet::create_record(&account));

        let block_number = 27;
        System::set_block_number(block_number);

        ReputationPallet::increase_creating(&account, points);

        let new_points = *points + (block_number - created) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: new_points.into(), updated: block_number })
        );
    });
}

#[test]
fn slash_takes_points_from_existing_record() {
    new_test_ext().execute_with(|| {
        let created = 1;
        System::set_block_number(created);
        let points = 42.into();
        let account = user();

        assert_noop!(
            ReputationPallet::slash(RuntimeOrigin::root(), account, points),
            Error::<Test>::AccountNotFound
        );

        assert!(ReputationPallet::create_record(&account));

        let block_number = 27;
        System::set_block_number(block_number);

        assert_ok!(ReputationPallet::slash(RuntimeOrigin::root(), account, points));

        let new_points = (block_number - created) * *REPUTATION_POINTS_PER_BLOCK - *points;
        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: new_points.into(), updated: block_number })
        );
        System::assert_last_event(Event::ReputationSlashed { account, points }.into());
    });
}

#[test]
fn slash_keeps_points_for_time_since_last_update() {
    new_test_ext().execute_with(|| {
        let updated = 10;
        System::set_block_number(updated);
        let account = user();
        let points = 100;
        assert_ok!(ReputationPallet::force_set_points(
            RuntimeOrigin::root(),
            account,
            points.into()
        ));

        let block_number = 50;
        System::set_block_number(block_number);
        // Larger than the stored points, so a slash taken before the points for time gives
        // another result.
        let slashed = 500.into();
        assert_ok!(ReputationPallet::slash(RuntimeOrigin::root(), account, slashed));

        let new_points =
            points + (block_number - updated) * *REPUTATION_POINTS_PER_BLOCK - *slashed;
        assert_eq!(
            AccountReputation::<Test>::get(account),
            Some(ReputationRecord { reputation: new_points.into(), updated: block_number })
        );
        System::assert_last_event(Event::ReputationSlashed { account, points: slashed }.into());
    });
}

#[test]
fn reputation_adds_points_for_time_since_last_update() {
    new_test_ext().execute_with(|| {
        let updated = 10;
        System::set_block_number(updated);
        let account = user();
        // Short of Vanguard 2 by less than the points for time below, so the tier changes too.
        let points = *ReputationPoint::from(Vanguard(2)) - 100;
        assert_ok!(ReputationPallet::force_set_points(
            RuntimeOrigin::root(),
            account,
            points.into()
        ));
        let record = AccountReputation::<Test>::get(account);

        let block_number = 50;
        System::set_block_number(block_number);

        let reputation = <ReputationPallet as ReputationInterface<u64>>::reputation(&account);
        let new_points = points + (block_number - updated) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(reputation.points(), new_points.into());
        assert_eq!(reputation.tier(), Some(Vanguard(2)));
        assert_eq!(AccountReputation::<Test>::get(account), record);
    });
}

#[test]
fn points_for_time_keep_tier_at_zero_rank() {
    new_test_ext().execute_with(|| {
        let updated = 10;
        System::set_block_number(updated);
        let account = user();
        assert_ok!(ReputationPallet::force_set_points(
            RuntimeOrigin::root(),
            account,
            Trailblazer(1).into()
        ));
        let slashed = 1_000_000;
        assert_ok!(ReputationPallet::slash(RuntimeOrigin::root(), account, slashed.into()));

        let block_number = 50;
        System::set_block_number(block_number);

        let reputation = <ReputationPallet as ReputationInterface<u64>>::reputation(&account);
        let new_points = *ReputationPoint::from(Trailblazer(1)) - slashed
            + (block_number - updated) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(reputation.points(), new_points.into());
        // The points alone would give Vanguard 3.
        assert_eq!(reputation.tier(), Some(Trailblazer(0)));
    });
}

#[test]
fn view_function_returns_reputation_at_current_block() {
    new_test_ext().execute_with(|| {
        let updated = 10;
        System::set_block_number(updated);
        let account = user();
        let points = 100;
        assert_ok!(ReputationPallet::force_set_points(
            RuntimeOrigin::root(),
            account,
            points.into()
        ));

        let block_number = 50;
        System::set_block_number(block_number);

        let new_points = points + (block_number - updated) * *REPUTATION_POINTS_PER_BLOCK;
        assert_eq!(view_reputation(account), Some(new_points.into()));
    });
}

#[test]
fn view_function_returns_none_without_record() {
    new_test_ext().execute_with(|| {
        let account = user();
        assert_eq!(AccountReputation::<Test>::get(account), None);

        assert_eq!(view_reputation(account), None);
    });
}

// Points don't come from `tier`: it inverts the mapping under test, so errors would cancel out.
#[rstest]
#[case(ReputationPoint::new(0), None)]
#[case(below(rank(1)), None)]
#[case(rank(1), Some(Vanguard(1)))]
#[case(below(rank(2)), Some(Vanguard(1)))]
#[case(rank(2), Some(Vanguard(2)))]
#[case(below(rank(3)), Some(Vanguard(2)))]
#[case(rank(3), Some(Vanguard(3)))]
#[case(below(rank(4)), Some(Vanguard(3)))]
#[case(rank(4), Some(Trailblazer(1)))]
#[case(below(rank(5)), Some(Trailblazer(1)))]
#[case(rank(5), Some(Trailblazer(2)))]
#[case(below(rank(6)), Some(Trailblazer(2)))]
#[case(rank(6), Some(Trailblazer(3)))]
#[case(below(rank(7)), Some(Trailblazer(3)))]
#[case(rank(7), Some(Ultramodern(1)))]
#[case(below(rank(8)), Some(Ultramodern(1)))]
#[case(rank(8), Some(Ultramodern(2)))]
#[case(below(rank(9)), Some(Ultramodern(2)))]
#[case(rank(9), Some(Ultramodern(3)))]
#[case(ReputationPoint::new(u64::MAX), Some(Ultramodern(u8::MAX - RANKS_PER_TIER * 2)))]
fn tier_matches_rank_of_points(
    #[case] points: ReputationPoint,
    #[case] expected: Option<ReputationTier>,
) {
    let mut reputation = Reputation::default();
    reputation.update(points);
    assert_eq!(reputation.tier, expected);
}

#[rstest]
#[case(Trailblazer(1), tier(Vanguard(3)), Trailblazer(0))]
#[case(Trailblazer(0), above(tier(Vanguard(2))), Trailblazer(0))]
#[case(Trailblazer(0), tier(Vanguard(3)), Trailblazer(0))]
#[case(Trailblazer(0), tier(Trailblazer(1)), Trailblazer(1))]
#[case(Trailblazer(1), tier(Vanguard(2)), Vanguard(2))]
#[case(Vanguard(2), tier(Ultramodern(2)), Ultramodern(2))]
#[case(Ultramodern(2), tier(Ultramodern(1)), Ultramodern(1))]
#[case(Ultramodern(1), tier(Trailblazer(3)), Ultramodern(0))]
#[case(Vanguard(2), tier(Vanguard(1)), Vanguard(1))]
#[case(Trailblazer(0), tier(Vanguard(2)), Vanguard(2))]
#[case(Trailblazer(0), tier(Vanguard(1)), Vanguard(1))]
#[case(Ultramodern(0), above(tier(Trailblazer(2))), Ultramodern(0))]
#[case(Ultramodern(0), tier(Trailblazer(2)), Trailblazer(2))]
#[case(Ultramodern(0), tier(Trailblazer(1)), Trailblazer(1))]
#[case(Ultramodern(1), tier(Trailblazer(1)), Trailblazer(1))]
#[case(Ultramodern(4), tier(Trailblazer(3)), Ultramodern(0))]
#[case(Ultramodern(0), tier(Vanguard(3)), Vanguard(3))]
fn falling_points_keep_tier_at_zero_rank(
    #[case] previous: ReputationTier,
    #[case] points: ReputationPoint,
    #[case] expected: ReputationTier,
) {
    let mut reputation = Reputation::from(previous);
    reputation.update(points);
    assert_eq!(reputation.tier, Some(expected));
}

#[test]
fn reputation_increase_adds_points() {
    let mut reputation = Reputation::default();
    let init_rep = reputation.points;

    reputation.increase(999.into());

    assert_eq!(*reputation.points, *init_rep + 999);
}

#[test]
fn reputation_decrease_subtracts_points() {
    let mut reputation = Reputation::default();
    reputation.update(1000.into());
    let init_rep = reputation.points;

    reputation.decrease(333.into());

    assert_eq!(*reputation.points, *init_rep - 333);
}

#[test]
fn from_rank_gives_minimum_points_of_rank() {
    for rank in 1..u8::MAX {
        let points = ReputationPoint::from_rank(rank);
        assert_eq!(rank, points.rank());
        let points_minus_1 = ReputationPoint::new(*points - 1);
        assert_eq!(rank - 1, points_minus_1.rank());
    }
}

fn user() -> u64 {
    frame_benchmarking::account("test", 1, 1)
}

fn view_reputation(account: u64) -> Option<Reputation> {
    let query = ReputationViewFunction::<Test>::new(account);
    let output = Test::execute_view_function(ReputationViewFunction::<Test>::id(), query.encode())
        .expect("Expected the view function to run");
    Decode::decode(&mut &output[..]).expect("Expected to decode the reputation")
}

fn rank(rank: u8) -> ReputationPoint {
    ReputationPoint::from_rank(rank)
}

fn tier(tier: ReputationTier) -> ReputationPoint {
    rank(tier.rank())
}

fn above(points: ReputationPoint) -> ReputationPoint {
    ReputationPoint::new(*points + 1)
}

fn below(points: ReputationPoint) -> ReputationPoint {
    ReputationPoint::new(*points - 1)
}
