//! Origins for Root or a collective. `N / D` is the share of the collective's members who have to
//! agree.

use super::CouncilCollective;
use crate::AccountId;
use frame_support::traits::EitherOfDiverse;
use frame_system::EnsureRoot;

pub type RootOrCouncilMoreThan<const N: u32, const D: u32> = EitherOfDiverse<
    EnsureRoot<AccountId>,
    pallet_collective::EnsureProportionMoreThan<AccountId, CouncilCollective, N, D>,
>;
