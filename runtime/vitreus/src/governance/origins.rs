//! Origins for Root or a collective. `N / D` is the share of the collective's members who have to
//! agree.

use super::{CouncilCollective, TechnicalCollective};
use crate::AccountId;
use frame_support::traits::EitherOfDiverse;
use frame_system::EnsureRoot;

pub type RootOrCouncilAtLeast<const N: u32, const D: u32> = EitherOfDiverse<
    EnsureRoot<AccountId>,
    pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, N, D>,
>;

pub type RootOrCouncilMoreThan<const N: u32, const D: u32> = EitherOfDiverse<
    EnsureRoot<AccountId>,
    pallet_collective::EnsureProportionMoreThan<AccountId, CouncilCollective, N, D>,
>;

pub type RootOrTechnicalCommitteeAtLeast<const N: u32, const D: u32> = EitherOfDiverse<
    EnsureRoot<AccountId>,
    pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, N, D>,
>;

pub type RootOrTechnicalCommitteeMoreThan<const N: u32, const D: u32> = EitherOfDiverse<
    EnsureRoot<AccountId>,
    pallet_collective::EnsureProportionMoreThan<AccountId, TechnicalCollective, N, D>,
>;
