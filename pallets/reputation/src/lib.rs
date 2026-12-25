//! Reputation pallet provides users behavior evaluation. Any user gets basic reputation reward per
//! block.
//!
//! The frequency of rewards/reputation updates is meant to be done by the pallet, which uses the
//! reputation. To calculate the reputation for all users you should call
//! `Pallet::update_points_for_time`. It's not an extrinsic, but it's cost operation because of the
//! iteration via accounts, so don't call it very often.
//!
//! Reputation is measured in `points`. The `points` can't be transfered, sold or bought. And you
//! should avoid any mechanism for points movement between accounts, because as you get reputation
//! per time, you could simply accumulate reputation between different accounts and get <N of
//! accounts>x points rewards.
//! Reputation Pallet Library
//!
//! This library provides the core functionality for evaluating user behavior within a Substrate-based blockchain.
//! It defines the structure and logic for rewarding reputation to users and updating their reputation points.
//!
//! # Features
//! - Grants basic reputation rewards to users for every block, promoting positive behavior.
//! - Includes functions for managing reputation updates across multiple users.
//! - Offers an efficient mechanism for bulk updates of reputation points, using `Pallet::update_points_for_time`.
//!
//! # Structure
//! - Contains the main entry points for the Reputation pallet, including public-facing functions.
//! - Defines key traits, storage items, and runtime configuration for the pallet.
//!
//! # Usage
//! - Call `Pallet::update_points_for_time` to perform reputation updates for all users, particularly when time-based changes are required.
//! - This function is computationally intensive, as it iterates through all accounts, and should therefore be used with caution to avoid frequent execution.
//!
//! # Dependencies
//! - Relies on Substrate FRAME macros and traits to build the pallet structure.
//! - Uses types like `points` to quantify reputation, which are updated based on user activity and specific conditions.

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
        /// Reputation of an account is forcibly updated with the new value. [account, points]
        ReputationSetForcibly { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is increased for the number of points. [account, points]
        ReputationIncreased { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is slashed for the number of points. [account, points]
        ReputationSlashed { account: T::AccountId, points: ReputationPoint },
        /// Reputation of an account is updated. [account, points]
        ReputationUpdated { account: T::AccountId, points: ReputationPoint },
        /// Failed increase reputation of an account. [account, error, points]
        ReputationIncreaseFailed {
            account: T::AccountId,
            error: DispatchError,
            points: ReputationPoint,
        },
        /// Reputation of all account is forcibly reset to the new value. [points]
        ReputationResetForcibly { points: ReputationPoint },
    }

    /// Pallet error type.
    #[pallet::error]
    #[derive(PartialEq, Clone)]
    pub enum Error<T> {
        /// Account not found
        AccountNotFound,
    }

    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// Force set reputation points for an account. Should be called by root.
        ///
        /// The associated account will be inserted in the store if it's not there.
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

        /// Increase the points for an account by the given amount. Should be called by root.
        ///
        /// The account should be in the store, otherwise this will return an error.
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

        /// Slash the points of an account by the given amount. Should be called by root.
        ///
        /// The account should be in the store, otherwise this will return an error.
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

        /// Force reset reputation points for all account. Should be called by root.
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

/// Notice that this pallet implements the `OnNewAccount` and `OnKilledAccount` traits from
/// `frame_support`. If you want any account to have associated reputation with it, you need to
/// specify `frame_system::Config` to use this pallet on `OnNewAccount`.
///
/// `OnKilledAccount` is used to remove orfan data from the store.
impl<T: Config> Pallet<T> {
    /// Updates the points for the time since the last time the account was updated.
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
        if AccountReputation::<T>::contains_key(who) {
            return;
        }

        let now = <frame_system::Pallet<T>>::block_number().saturated_into();
        let new_rep = ReputationRecord::with_blocknumber(now);
        AccountReputation::<T>::insert(who, new_rep);
    }
}

impl<T: Config> OnKilledAccount<T::AccountId> for Pallet<T> {
    fn on_killed_account(who: &T::AccountId) {
        AccountReputation::<T>::remove(who);
    }
}
