// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Alexander Pastushenka

use crate::Config;
use alloc::vec::Vec;
use frame_support::{
    pallet_prelude::*, sp_runtime::traits::StaticLookup, traits::fungibles, BoundedBTreeMap,
};
use pallet_proxy::BlockNumberFor;

pub type BalanceOf<T> =
    <<T as Config>::Assets as fungibles::Inspect<<T as frame_system::Config>::AccountId>>::Balance;

pub(crate) type AccountIdLookupOf<T> =
    <<T as frame_system::Config>::Lookup as StaticLookup>::Source;

pub type AssetLimitOf<T> = AssetLimit<BalanceOf<T>, BlockNumberFor<T>>;

pub type SpendLimitOf<T> =
    SpendLimit<<T as Config>::AssetKind, BalanceOf<T>, BlockNumberFor<T>, <T as Config>::MaxAssets>;

pub type AllowanceOf<T> = Allowance<<T as Config>::AssetKind, BalanceOf<T>, BlockNumberFor<T>>;

/// The limit on one asset, as the owner sets it.
///
/// Amounts are in base units of the asset.
#[derive(
    Clone,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    RuntimeDebug,
    TypeInfo,
    MaxEncodedLen,
)]
pub struct AssetLimit<Balance, BlockNumber> {
    /// Most the delegate may spend in total, or in each period if `period` is set.
    pub max: Balance,
    /// Length of a period in blocks, at the start of which the budget is renewed.
    ///
    /// `None` makes the budget one-off, and 0 is not allowed.
    pub period: Option<BlockNumber>,
    /// Most the delegate may spend in one call.
    pub per_call: Option<Balance>,
}

/// What the delegate may do with assets that a limit does not list.
#[derive(
    Clone,
    Copy,
    Default,
    Encode,
    Decode,
    DecodeWithMemTracking,
    Eq,
    PartialEq,
    RuntimeDebug,
    TypeInfo,
    MaxEncodedLen,
)]
pub enum UnlistedAssets {
    /// The delegate may not spend them.
    #[default]
    Deny,
    /// The delegate may spend them without a limit.
    Unlimited,
}

/// The limit on one asset with what was spent of it.
#[derive(Clone, Encode, Decode, Eq, PartialEq, RuntimeDebug, TypeInfo, MaxEncodedLen)]
pub struct AssetLimitDetails<Balance, BlockNumber> {
    pub limit: AssetLimit<Balance, BlockNumber>,
    /// Spent in the current period, or in total if the budget is one-off.
    pub spent: Balance,
    /// Block the current period started at.
    ///
    /// Periods follow one another from the block the limit was set at, so they don't drift.
    pub period_start: BlockNumber,
}

/// The spending limit of a proxy.
#[derive(Clone, Encode, Decode, Eq, PartialEq, RuntimeDebug, TypeInfo, MaxEncodedLen)]
#[scale_info(skip_type_params(MaxAssets))]
pub struct SpendLimit<AssetKind: Ord, Balance, BlockNumber, MaxAssets: Get<u32>> {
    pub assets: BoundedBTreeMap<AssetKind, AssetLimitDetails<Balance, BlockNumber>, MaxAssets>,
    pub unlisted: UnlistedAssets,
}

/// When a proxy may be used, in blocks on the clock of `pallet-proxy`.
#[derive(Clone, Encode, Decode, Eq, PartialEq, RuntimeDebug, TypeInfo, MaxEncodedLen)]
pub struct ValidityWindow<BlockNumber> {
    /// Calls before this block are rejected.
    pub start: Option<BlockNumber>,
    /// Calls from this block on are rejected.
    pub end: Option<BlockNumber>,
}

/// What the delegate of a proxy may still spend of one asset.
#[derive(Clone, Encode, Decode, Eq, PartialEq, RuntimeDebug, TypeInfo)]
pub struct AssetAllowance<AssetKind, Balance, BlockNumber> {
    pub asset: AssetKind,
    pub limit: AssetLimit<Balance, BlockNumber>,
    /// Left in the current period, or 0 outside the validity window of the proxy.
    pub remaining: Balance,
    /// Block the next period starts at, if the limit has a period.
    pub next_period_start: Option<BlockNumber>,
}

/// What the delegate of a proxy may still spend.
#[derive(Clone, Encode, Decode, Eq, PartialEq, RuntimeDebug, TypeInfo)]
pub struct Allowance<AssetKind, Balance, BlockNumber> {
    pub assets: Vec<AssetAllowance<AssetKind, Balance, BlockNumber>>,
    pub unlisted: UnlistedAssets,
}
