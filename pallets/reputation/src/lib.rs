//! Reputation of accounts, measured in points that grow with time spent in the network.
//!
//! An account's reputation is a [`ReputationRecord`] in [`AccountReputation`]. Its [`Reputation`]
//! holds the points and a [`ReputationTier`], which [`Reputation::update`] recalculates when the
//! points change.
//!
//! The points for time are [`REPUTATION_POINTS_PER_BLOCK`] for every block since the record's
//! `updated` block. [`ReputationInterface::update_points_for_time`] adds them to every record, and
//! the pallet that reads reputation decides when to call it. Other pallets read and change
//! reputation through [`ReputationInterface`], which [`Pallet`] implements. Root can change the
//! points through the pallet's calls.
//!
//! Points can't be transferred, sold or bought. Don't add a way to move them between accounts.
//! Every account earns points for time, so moving them would let one holder collect the points of
//! many accounts.
//!
//! The [`OnNewAccount`] implementation of [`Pallet`] creates a record for a new account, and the
//! [`OnKilledAccount`] one removes the record of a killed account.

#![cfg_attr(not(feature = "std"), no_std)]
#![warn(clippy::all)]
#![warn(missing_docs)]

use frame_support::{
    pallet_prelude::DispatchResult,
    traits::{OnKilledAccount, OnNewAccount},
};
use sp_runtime::SaturatedConversion;

pub use pallet::*;
pub use types::*;

#[cfg(test)]
mod mock;

#[cfg(test)]
mod tests;

#[cfg(feature = "runtime-benchmarks")]
mod benchmarking;
mod types;
pub mod weights;

// because substrate's macros won't allow us to add docs in some places
#[allow(missing_docs)]
#[frame_support::pallet]
pub mod pallet {
    use crate::{weights::WeightInfo, ReputationPoint, ReputationRecord, ReputationTier};
    use frame_support::pallet_prelude::*;
    use frame_system::pallet_prelude::*;
    use sp_runtime::SaturatedConversion;
    use sp_std::vec::Vec;

    #[pallet::pallet]
    pub struct Pallet<T>(_);

    /// Configure the pallet by specifying the parameters and types on which it depends.
    #[pallet::config]
    pub trait Config: frame_system::Config {
        /// Type representing the weight of this pallet
        type WeightInfo: WeightInfo;
    }

    /// Reputation per account storage.
    #[pallet::storage]
    #[pallet::getter(fn reputation)]
    pub type AccountReputation<T: Config> =
        StorageMap<_, Twox64Concat, T::AccountId, ReputationRecord>;

    /// Pallet event type.
    #[pallet::event]
    #[pallet::generate_deposit(pub fn deposit_event)]
    pub enum Event<T: Config> {
        /// Reputation of an account is forcibly updated with the new value.
        ReputationSetForcibly { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is increased by the number of points.
        ReputationIncreased { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is slashed by the number of points.
        ReputationSlashed { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is updated.
        ReputationUpdated { account: T::AccountId, points: ReputationPoint },
        /// Failed to increase the reputation of an account.
        ReputationIncreaseFailed {
            account: T::AccountId,
            error: DispatchError,
            points: ReputationPoint,
        },
        /// Reputation of all accounts is forcibly reset to the new value.
        ReputationResetForcibly { points: ReputationPoint },
    }

    /// Pallet error type.
    #[pallet::error]
    #[derive(PartialEq, Clone)]
    pub enum Error<T> {
        /// The account has no reputation record.
        AccountNotFound,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// Force set reputation points for an account.
        ///
        /// The dispatch origin must be Root. The account's record is created if it has none.
        #[pallet::call_index(0)]
        #[pallet::weight(T::WeightInfo::force_set_points())]
        pub fn force_set_points(
            origin: OriginFor<T>,
            account: T::AccountId,
            points: ReputationPoint,
        ) -> DispatchResult {
            ensure_root(origin)?;
            let updated = <frame_system::Pallet<T>>::block_number().saturated_into();

            <AccountReputation<T>>::insert(
                &account,
                ReputationRecord { reputation: points.into(), updated },
            );

            Self::deposit_event(Event::ReputationSetForcibly { account, points });

            Ok(())
        }

        /// Increase the points for an account by the given amount.
        ///
        /// The dispatch origin must be Root. Fails with `AccountNotFound` if the account has no
        /// reputation record.
        #[pallet::call_index(1)]
        #[pallet::weight(T::WeightInfo::increase_points())]
        pub fn increase_points(
            origin: OriginFor<T>,
            account: T::AccountId,
            points: ReputationPoint,
        ) -> DispatchResult {
            ensure_root(origin)?;
            Self::do_increase_points(&account, points)?;
            Ok(())
        }

        /// Slash the points of an account by the given amount.
        ///
        /// The dispatch origin must be Root. Fails with `AccountNotFound` if the account has no
        /// reputation record.
        #[pallet::call_index(2)]
        #[pallet::weight(T::WeightInfo::slash())]
        pub fn slash(
            origin: OriginFor<T>,
            account: T::AccountId,
            points: ReputationPoint,
        ) -> DispatchResult {
            ensure_root(origin)?;
            Self::do_slash(&account, points)?;
            Ok(())
        }

        /// Update points for a single account with reputation points for time being in the network.
        /// Can be called by any signed origin.
        ///
        /// If an account is not exists, it will be created with 0 points.
        #[pallet::call_index(3)]
        #[pallet::weight(T::WeightInfo::update_points())]
        pub fn update_points(origin: OriginFor<T>, account: T::AccountId) -> DispatchResult {
            let _ = ensure_signed(origin)?;
            let now = <frame_system::Pallet<T>>::block_number().saturated_into();
            let mut record = <AccountReputation<T>>::get(&account)
                .unwrap_or_else(|| ReputationRecord::with_blocknumber(now));
            record.update_with_block_number(now);
            let points = record.reputation.points;

            <AccountReputation<T>>::insert(&account, record);

            Self::deposit_event(Event::ReputationUpdated { account, points });

            Ok(())
        }

        /// Force reset reputation points for all accounts.
        ///
        /// The dispatch origin must be Root. Every record gets the points of Vanguard 1.
        #[pallet::call_index(4)]
        #[pallet::weight(T::WeightInfo::force_reset_points())]
        pub fn force_reset_points(origin: OriginFor<T>) -> DispatchResult {
            ensure_root(origin)?;
            let updated = <frame_system::Pallet<T>>::block_number().saturated_into();

            let points = ReputationPoint::from(ReputationTier::Vanguard(1));

            <AccountReputation<T>>::translate_values::<ReputationRecord, _>(|_| {
                Some(ReputationRecord { reputation: points.into(), updated })
            });

            Self::deposit_event(Event::ReputationResetForcibly { points });

            Ok(())
        }
    }

    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        /// Accounts with preset reputation.
        pub accounts: Vec<(T::AccountId, ReputationRecord)>,
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            for (account, reputation) in &self.accounts {
                AccountReputation::<T>::insert(account, reputation);
            }
        }
    }
}

impl<T: Config> Pallet<T> {
    /// Updates the points for the time since the last time the account was updated.
    ///
    /// It iterates over all records, so don't call it often.
    pub fn update_points_for_time() {
        let now = <frame_system::Pallet<T>>::block_number().saturated_into();
        AccountReputation::<T>::translate(|_: T::AccountId, mut old: ReputationRecord| {
            old.update_with_block_number(now);
            Some(old)
        });
    }

    /// Actually do the slash.
    pub fn do_slash(account: &T::AccountId, points: ReputationPoint) -> DispatchResult {
        let updated = <frame_system::Pallet<T>>::block_number().saturated_into();

        AccountReputation::<T>::try_mutate_exists(account, |value| {
            value
                .as_mut()
                .map(|old| {
                    old.reputation.decrease(points);
                    old.updated = updated;
                })
                .ok_or(Error::<T>::AccountNotFound)
        })?;

        Self::deposit_event(Event::ReputationSlashed { account: account.clone(), points });

        Ok(())
    }

    /// Increase the points for an account by the given amount, creating it if it doesn't exist.
    pub fn increase_creating(account: &T::AccountId, points: ReputationPoint) {
        AccountReputation::<T>::mutate(account, |old| match old {
            Some(rec) => rec.reputation.increase(points),
            None => *old = Some(ReputationRecord::from(points)),
        });
    }

    /// Actually increase points.
    pub fn do_increase_points(account: &T::AccountId, points: ReputationPoint) -> DispatchResult {
        <AccountReputation<T>>::try_mutate_exists(account, |value| {
            value
                .as_mut()
                .map(|old| {
                    old.reputation.increase(points);
                })
                .ok_or(Error::<T>::AccountNotFound)
        })?;

        Ok(())
    }
}

impl<T: Config> OnNewAccount<T::AccountId> for Pallet<T> {
    fn on_new_account(who: &T::AccountId) {
        Self::create_record(who);
    }
}

impl<T: Config> OnKilledAccount<T::AccountId> for Pallet<T> {
    fn on_killed_account(who: &T::AccountId) {
        AccountReputation::<T>::remove(who);
    }
}

/// Reputation of accounts, as other pallets read and change it.
pub trait ReputationInterface<AccountId> {
    /// The reputation of `who`.
    ///
    /// An account without a record has the default reputation, with no points and no tier.
    fn reputation(who: &AccountId) -> Reputation;

    /// Create a record for `who` with no points, earning points for time from the current block.
    ///
    /// Returns `false` and changes nothing if `who` already has a record.
    fn create_record(who: &AccountId) -> bool;

    /// Add `points` to the reputation of `who`, creating a record if it has none.
    fn increase_creating(who: &AccountId, points: ReputationPoint);

    /// Add `points` to the reputation of `who` if it has a record.
    ///
    /// Otherwise the reputation doesn't change. The implementation reports the failure itself, so
    /// the caller has nothing to handle.
    fn increase_existing(who: &AccountId, points: ReputationPoint);

    /// Take `points` from the reputation of `who`.
    ///
    /// The points don't go below zero. Fails if `who` has no record.
    fn slash(who: &AccountId, points: ReputationPoint) -> DispatchResult;

    /// Add the points for time up to the current block to every record.
    fn update_points_for_time();
}

impl<T: Config> ReputationInterface<T::AccountId> for Pallet<T> {
    fn reputation(who: &T::AccountId) -> Reputation {
        AccountReputation::<T>::get(who)
            .map(|record| record.reputation)
            .unwrap_or_default()
    }

    fn create_record(who: &T::AccountId) -> bool {
        if AccountReputation::<T>::contains_key(who) {
            return false;
        }

        let now = <frame_system::Pallet<T>>::block_number().saturated_into();
        AccountReputation::<T>::insert(who, ReputationRecord::with_blocknumber(now));
        true
    }

    fn increase_creating(who: &T::AccountId, points: ReputationPoint) {
        Self::increase_creating(who, points)
    }

    fn increase_existing(who: &T::AccountId, points: ReputationPoint) {
        if let Err(error) = Self::do_increase_points(who, points) {
            Self::deposit_event(Event::ReputationIncreaseFailed {
                account: who.clone(),
                error,
                points,
            });
        }
    }

    fn slash(who: &T::AccountId, points: ReputationPoint) -> DispatchResult {
        Self::do_slash(who, points)
    }

    fn update_points_for_time() {
        Self::update_points_for_time()
    }
}
