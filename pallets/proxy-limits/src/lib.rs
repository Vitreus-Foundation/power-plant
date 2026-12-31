// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Alexander Pastushenka

//! Spending limits, validity windows and recipient lists for the proxies of [`pallet_proxy`].
//!
//! A proxy is identified by its owner (the real account), its delegate and its proxy type. The
//! owner sets each rule of a proxy with its own call, usually all in one `batch_all` with
//! `Proxy::add_proxy`: [`Pallet::set_spend_limit`], [`Pallet::set_validity`] and
//! [`Pallet::set_recipients`]. Clients read the rules through the view functions
//! [`Pallet::allowance`], [`Pallet::validity`] and [`Pallet::recipients`], and check a call in
//! advance with [`Pallet::check_call`]. When `pallet-proxy` removes a proxy, the pallet deletes
//! the rules of that proxy and returns their deposits, so removing a proxy is all it takes to
//! revoke it.

#![cfg_attr(not(feature = "std"), no_std)]
// The calls and view functions are stubs until the rules are implemented.
#![allow(unused_variables, dead_code)]

extern crate alloc;

pub mod traits;
pub use traits::*;

pub mod types;
pub use types::*;

#[cfg(test)]
mod mock;

pub use pallet::*;

#[frame_support::pallet(dev_mode)]
pub mod pallet {
    use crate::{traits::DescribeCall, types::*};
    use alloc::vec::Vec;
    use frame_support::{
        pallet_prelude::*,
        traits::{fungibles, Consideration, Contains, Footprint},
    };
    use frame_system::pallet_prelude::OriginFor;
    use pallet_proxy::BlockNumberFor;

    const STORAGE_VERSION: StorageVersion = StorageVersion::new(0);

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    #[pallet::config]
    pub trait Config: frame_system::Config + pallet_proxy::Config {
        /// An asset that limits are set in, the native token included.
        type AssetKind: Parameter + MaxEncodedLen + Ord;

        /// The assets whose balances are measured to find out what a call spent.
        type Assets: fungibles::Inspect<Self::AccountId, AssetId = Self::AssetKind>;

        /// The deposit held for each limit, window and recipient list.
        type Consideration: Consideration<Self::AccountId, Footprint>;

        /// The proxy types that may be used only within a spending limit.
        type SpendLimitedTypes: Contains<Self::ProxyType>;

        /// What the calls made through spend-limited proxies do with assets.
        type CallDescriptions: DescribeCall<
            Self::ProxyType,
            <Self as frame_system::Config>::RuntimeCall,
            Self::AccountId,
            Self::AssetKind,
        >;

        /// Most assets one limit may list.
        #[pallet::constant]
        type MaxAssets: Get<u32>;

        /// Most accounts one recipient list may hold.
        #[pallet::constant]
        type MaxRecipients: Get<u32>;
    }

    #[pallet::composite_enum]
    pub enum HoldReason {
        /// Deposit for a limit, a window or a recipient list of a proxy.
        #[codec(index = 0)]
        Deposit,
    }

    /// Spending limits of proxies, by owner, delegate and proxy type.
    ///
    /// Not a stable interface: clients read limits through the view function `allowance`.
    #[pallet::storage]
    pub type SpendLimits<T: Config> = StorageNMap<
        _,
        (
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::ProxyType>,
        ),
        (SpendLimitOf<T>, T::Consideration),
    >;

    /// Validity windows of proxies, by owner, delegate and proxy type.
    ///
    /// Not a stable interface: clients read windows through the view function `validity`.
    #[pallet::storage]
    pub type ValidityWindows<T: Config> = StorageNMap<
        _,
        (
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::ProxyType>,
        ),
        (ValidityWindow<BlockNumberFor<T>>, T::Consideration),
    >;

    /// Recipient lists of proxies, by owner, delegate and proxy type.
    ///
    /// Not a stable interface: clients read lists through the view function `recipients`.
    #[pallet::storage]
    pub type RecipientLists<T: Config> = StorageNMap<
        _,
        (
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::AccountId>,
            NMapKey<Blake2_128Concat, T::ProxyType>,
        ),
        (BoundedVec<T::AccountId, T::MaxRecipients>, T::Consideration),
    >;

    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// The spending limit of a proxy was set or replaced.
        SpendLimitSet { delegator: T::AccountId, delegatee: T::AccountId, proxy_type: T::ProxyType },
        /// The spending limit of a proxy was cleared.
        ///
        /// Calls through the proxy are rejected until a new limit is set.
        SpendLimitCleared {
            delegator: T::AccountId,
            delegatee: T::AccountId,
            proxy_type: T::ProxyType,
        },
        /// The validity window of a proxy was set or replaced.
        ValiditySet {
            delegator: T::AccountId,
            delegatee: T::AccountId,
            proxy_type: T::ProxyType,
            start: Option<BlockNumberFor<T>>,
            end: Option<BlockNumberFor<T>>,
        },
        /// The validity window of a proxy was cleared.
        ValidityCleared {
            delegator: T::AccountId,
            delegatee: T::AccountId,
            proxy_type: T::ProxyType,
        },
        /// The recipient list of a proxy was set or replaced.
        RecipientsSet { delegator: T::AccountId, delegatee: T::AccountId, proxy_type: T::ProxyType },
        /// The recipient list of a proxy was cleared.
        RecipientsCleared {
            delegator: T::AccountId,
            delegatee: T::AccountId,
            proxy_type: T::ProxyType,
        },
        /// A call through a proxy spent an asset within its limit.
        ///
        /// Only assets that the limit lists are reported. `remaining` is what is left of the limit
        /// on the asset in the current period.
        Spent {
            delegator: T::AccountId,
            delegatee: T::AccountId,
            proxy_type: T::ProxyType,
            asset: T::AssetKind,
            amount: BalanceOf<T>,
            remaining: BalanceOf<T>,
        },
        /// The rules of a removed proxy were deleted.
        ///
        /// Their deposits were returned to the owner.
        RulesRemoved { delegator: T::AccountId, delegatee: T::AccountId, proxy_type: T::ProxyType },
    }

    #[pallet::error]
    pub enum Error<T> {
        /// The proxy does not exist; add it with `Proxy::add_proxy` first.
        ProxyNotFound,
        /// This rule cannot be set for a proxy of this type.
        RuleNotAllowed,
        /// The proxy has no such rule to clear.
        RuleNotSet,
        /// The limit lists no assets, an asset twice or one that does not exist, or a zero period.
        InvalidSpendLimit,
        /// The window has neither a start nor an end, or lasts zero blocks.
        InvalidValidityWindow,
        /// The recipient list holds an account twice.
        InvalidRecipientList,
        /// The proxy has no spending limit; its owner can set one with `set_spend_limit`.
        NoSpendLimit,
        /// The call would spend more of an asset than is left of its limit.
        SpendLimitExceeded,
        /// The call would spend more of an asset than its per-call limit.
        PerCallLimitExceeded,
        /// The call spends an asset that the limit does not list.
        UnlistedAsset,
        /// The validity window of the proxy has not started yet.
        NotYetValid,
        /// The validity window of the proxy has ended.
        Expired,
        /// The runtime does not describe this call, so a proxy with limits cannot make it.
        UndescribedCall,
        /// The call sends assets to an account that is not on the recipient list of the proxy.
        UnlistedRecipient,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// Set or replace the spending limit of a proxy.
        ///
        /// The proxy is the one from the origin to `delegate` with `proxy_type`. It must exist
        /// and be of a spend-limited type. The list replaces the previous one: assets that stay
        /// on it keep what was spent in the current period, new ones start from zero. Changing the
        /// period of an asset starts a new period and keeps what was spent in the current one, so
        /// a shorter period does not refill the budget. `unlisted` says whether the delegate may
        /// spend assets that the list does not name. A deposit is held for the limit and returned
        /// when the limit is cleared or the proxy is removed. Only the owner can call it, directly
        /// or through a proxy of type `Any`.
        #[pallet::call_index(0)]
        pub fn set_spend_limit(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
            assets: BoundedVec<(T::AssetKind, AssetLimitOf<T>), T::MaxAssets>,
            unlisted: UnlistedAssets,
        ) -> DispatchResult {
            todo!()
        }

        /// Clear the spending limit of a proxy.
        ///
        /// The proxy stays, but calls through it are rejected until a new limit is set. The
        /// deposit is returned. Only the owner can call it, directly or through a proxy of type
        /// `Any`.
        #[pallet::call_index(1)]
        pub fn clear_spend_limit(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
        ) -> DispatchResult {
            todo!()
        }

        /// Set or replace when a proxy may be used.
        ///
        /// `starts_in` counts from now, `duration` from the start or, without one, from now.
        /// Both are in blocks on the clock of `pallet-proxy`. At least one must be set, and
        /// `duration` must not be 0. Calls before the start or from the end on are rejected. Not
        /// for proxies of type `Any`. A deposit is held for the window and returned when the
        /// window is cleared or the proxy is removed. Only the owner can call it, directly or
        /// through a proxy of type `Any`.
        #[pallet::call_index(2)]
        pub fn set_validity(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
            starts_in: Option<BlockNumberFor<T>>,
            duration: Option<BlockNumberFor<T>>,
        ) -> DispatchResult {
            todo!()
        }

        /// Clear the validity window of a proxy.
        ///
        /// The proxy can then be used without a time limit. The deposit is returned. Only the
        /// owner can call it, directly or through a proxy of type `Any`.
        #[pallet::call_index(3)]
        pub fn clear_validity(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
        ) -> DispatchResult {
            todo!()
        }

        /// Set or replace the accounts a proxy may send assets to.
        ///
        /// The owner is always allowed and need not be listed, so an empty list allows only the
        /// owner. Calls that send assets anywhere else are rejected. Only for proxies of a
        /// spend-limited type. A deposit is held for the list and returned when the list is
        /// cleared or the proxy is removed. Only the owner can call it, directly or through a proxy
        /// of type `Any`.
        #[pallet::call_index(4)]
        pub fn set_recipients(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
            recipients: BoundedVec<T::AccountId, T::MaxRecipients>,
        ) -> DispatchResult {
            todo!()
        }

        /// Clear the recipient list of a proxy.
        ///
        /// The proxy can then send assets to any account. The deposit is returned. Only the
        /// owner can call it, directly or through a proxy of type `Any`.
        #[pallet::call_index(5)]
        pub fn clear_recipients(
            origin: OriginFor<T>,
            delegate: AccountIdLookupOf<T>,
            proxy_type: T::ProxyType,
        ) -> DispatchResult {
            todo!()
        }
    }

    #[pallet::view_functions]
    impl<T: Config> Pallet<T> {
        /// Whether the rules of a proxy would let a call through.
        ///
        /// Checks that the proxy exists and its type allows `call`, that its validity window is
        /// open, that a spend-limited proxy has a limit, and that the assets and recipients the
        /// runtime describes for the call are allowed. Returns the error the call would fail
        /// with: `NotProxy` of `pallet-proxy` if there is no such proxy, `CallFiltered` of
        /// `frame_system` if its type does not allow the call, otherwise an error of this pallet.
        /// Amounts are not checked, since what a call spends is known only after it runs. Nor is
        /// the announcement that a proxy with a delay needs.
        pub fn check_call(
            real: T::AccountId,
            delegate: T::AccountId,
            proxy_type: T::ProxyType,
            call: <T as frame_system::Config>::RuntimeCall,
        ) -> Result<(), DispatchError> {
            todo!()
        }

        /// What the delegate of a proxy may still spend.
        ///
        /// `None` if the proxy has no spending limit. The amounts are already renewed if a period
        /// has passed, and are 0 outside the validity window of the proxy.
        pub fn allowance(
            real: T::AccountId,
            delegate: T::AccountId,
            proxy_type: T::ProxyType,
        ) -> Option<AllowanceOf<T>> {
            todo!()
        }

        /// The validity window of a proxy, in blocks on the clock of `pallet-proxy`.
        pub fn validity(
            real: T::AccountId,
            delegate: T::AccountId,
            proxy_type: T::ProxyType,
        ) -> Option<ValidityWindow<BlockNumberFor<T>>> {
            todo!()
        }

        /// The accounts a proxy may send assets to besides its owner.
        ///
        /// `None` if the proxy may send assets to any account.
        pub fn recipients(
            real: T::AccountId,
            delegate: T::AccountId,
            proxy_type: T::ProxyType,
        ) -> Option<Vec<T::AccountId>> {
            todo!()
        }
    }
}
