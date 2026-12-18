//! # Vitreus Energy Broker pallet

#![cfg_attr(not(feature = "std"), no_std)]
#![warn(missing_docs)]
#![allow(clippy::result_unit_err, clippy::too_many_arguments)]

mod converter;
pub use converter::{AssetConverter, FixedPathAssetConverter};

#[cfg(feature = "runtime-benchmarks")]
mod benchmarking;
#[cfg(feature = "runtime-benchmarks")]
pub use benchmarking::BenchmarkHelper;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod mock;

pub use pallet::*;

use frame_support::{
    defensive,
    storage::with_storage_layer,
    traits::{
        fungibles::{Balanced, Credit, Inspect, Mutate},
        tokens::{
            Balance,
            Fortitude::Polite,
            Precision::{BestEffort, Exact},
            Preservation::{Expendable, Preserve},
        },
        Contains, OnUnbalanced,
    },
    PalletId,
};
use sp_runtime::{
    helpers_128bit::multiply_by_rational_with_rounding,
    traits::{
        AccountIdConversion, Bounded, CheckedAdd, CheckedDiv, CheckedMul, Ensure, Get, One,
        StaticLookup, UniqueSaturatedInto, Zero,
    },
    DispatchError, FixedPointNumber, FixedU128, Rounding, Saturating, TokenError, Vec,
};
use vitreus_runtime_common::{
    MaxAmountOut, OnEnergyBurn, OnEnergySell, OnSessionChange, QuotePrice, SessionIndex, Swap,
    Warehouse,
};

type AccountIdLookupOf<T> = <<T as frame_system::Config>::Lookup as StaticLookup>::Source;

#[frame_support::pallet]
pub mod pallet {
    use super::*;
    use frame_support::pallet_prelude::*;
    use frame_system::pallet_prelude::*;

    const STORAGE_VERSION: StorageVersion = StorageVersion::new(1);

    /// Denominator of swap fees: a fee of 10 takes 10 / 1000 of the input amount, i.e. 1%.
    const FEE_DENOMINATOR: u32 = 1000;

    #[pallet::pallet]
    #[pallet::storage_version(STORAGE_VERSION)]
    pub struct Pallet<T>(_);

    #[pallet::config]
    pub trait Config: frame_system::Config {
        /// The origin which can manage parameters of this pallet.
        type ManageOrigin: EnsureOrigin<Self::RuntimeOrigin>;

        /// The type in which the assets for swapping are measured.
        type Balance: Balance;

        /// A type used for calculations concerning the `Balance` type to avoid possible overflows.
        type HigherPrecisionBalance: Ensure
            + From<u32>
            + From<Self::Balance>
            + TryInto<Self::Balance>;

        /// Type of asset class, sourced from [`Config::Assets`], utilized to offer liquidity.
        type AssetKind: Parameter + MaxEncodedLen;

        /// Registry of assets utilized for providing liquidity.
        type Assets: Inspect<Self::AccountId, AssetId = Self::AssetKind, Balance = Self::Balance>
            + Mutate<Self::AccountId>
            + Balanced<Self::AccountId>;

        /// A type used for conversion between assets.
        type AssetConverter: AssetConverter<Self>;

        /// Accounts that will not be charged swap fees.
        type FeelessAccounts: Contains<Self::AccountId>;

        /// Handler for the [`Config::SwapFee`].
        type SwapFeeTarget: OnUnbalanced<Credit<Self::AccountId, Self::Assets>>;

        /// Handler for when energy has been sold.
        type OnEnergySell: OnEnergySell<Self::Balance>;

        /// A % the energy broker will take of every swap. Represents 10ths of a percent.
        #[pallet::constant]
        type SwapFee: Get<u32>;

        /// Identifier of energy asset.
        #[pallet::constant]
        type EnergyAsset: Get<Self::AssetKind>;

        /// The count of sessions used for calculating burned energy.
        /// Decreasing it requires a migration, or stale entries stay in `TotalEnergyBurn` forever.
        #[pallet::constant]
        type BurnedEnergySessionsCount: Get<u32>;

        /// Chooses the swap path and the liquidity asset for the benchmarks.
        #[cfg(feature = "runtime-benchmarks")]
        type BenchmarkHelper: BenchmarkHelper<Self::AssetKind>;
    }

    /// The maximum amount of energy that the broker can store.
    #[pallet::storage]
    pub type EnergyCapacity<T: Config> = StorageValue<_, T::Balance, ValueQuery>;

    /// An override value for the energy capacity.
    #[pallet::storage]
    pub type EnergyCapacityOverride<T: Config> = StorageValue<_, T::Balance>;

    /// The total energy burned during the session.
    #[pallet::storage]
    pub type SessionEnergyBurn<T: Config> = StorageValue<_, T::Balance, ValueQuery>;

    /// The total energy burned per session.
    #[pallet::storage]
    pub type EnergyBurn<T: Config> = StorageMap<_, Twox64Concat, SessionIndex, T::Balance>;

    /// The total energy burned during last `BurnedEnergySessionsCount` sessions.
    #[pallet::storage]
    pub type TotalEnergyBurn<T: Config> = StorageValue<_, T::Balance, ValueQuery>;

    // Pallet's events.
    #[pallet::event]
    #[pallet::generate_deposit(pub(super) fn deposit_event)]
    pub enum Event<T: Config> {
        /// Liquidity was added to the broker by `force_add_liquidity`.
        LiquidityAdded {
            /// The account that the liquidity was taken from.
            source: T::AccountId,
            /// The asset that was added.
            asset: T::AssetKind,
            /// The amount that was added.
            amount: T::Balance,
        },
        /// A swap was executed, by a swap extrinsic or on behalf of another pallet.
        SwapExecuted {
            /// The account the input was taken from.
            who: T::AccountId,
            /// The account that received the output.
            recipient: T::AccountId,
            /// The swapped assets.
            path: (T::AssetKind, T::AssetKind),
            /// The amount of the first asset taken from `who`, the fee included.
            amount_in: T::Balance,
            /// The amount of the second asset that was received.
            amount_out: T::Balance,
        },
        /// Energy above the warehouse capacity was burned.
        EnergyBurned {
            /// The amount that was burned.
            amount: T::Balance,
        },
        /// The capacity override was set, or removed with `None`; it applies from the next session.
        EnergyCapacityForceSet {
            /// The override, or `None` to derive the capacity from the energy burned in the last
            /// `BurnedEnergySessionsCount` sessions.
            amount: Option<T::Balance>,
        },
        /// The capacity was set for the new session, possibly unchanged.
        EnergyCapacityUpdated {
            /// The capacity.
            amount: T::Balance,
        },
    }

    #[pallet::genesis_config]
    #[derive(frame_support::DefaultNoBound)]
    pub struct GenesisConfig<T: Config> {
        /// `Some(amount)` fixes the capacity at a non-zero `amount` until `force_set_capacity`
        /// changes it. `None` leaves it unlimited until some energy is burned, and from then on
        /// derives it from the energy burned in the last `BurnedEnergySessionsCount` sessions.
        pub energy_capacity: Option<T::Balance>,
    }

    #[pallet::genesis_build]
    impl<T: Config> BuildGenesisConfig for GenesisConfig<T> {
        fn build(&self) {
            match self.energy_capacity {
                Some(capacity) => {
                    assert!(!capacity.is_zero(), "energy capacity must be non-zero");
                    EnergyCapacity::<T>::put(capacity);
                    EnergyCapacityOverride::<T>::put(capacity);
                },
                None => EnergyCapacity::<T>::put(T::Balance::max_value()),
            }
        }
    }

    #[pallet::error]
    pub enum Error<T> {
        /// An arithmetic overflow happened, or the swap fee is 100% or more.
        Overflow,
        /// Amount can't be zero.
        ZeroAmount,
        /// The broker could not take the swap input.
        DepositFailed,
        /// The path cannot currently supply the amount out.
        InsufficientLiquidity,
        /// Calculated amount out is less than provided minimum amount.
        ProvidedMinimumNotSufficientForSwap,
        /// Provided maximum amount is not sufficient for swap.
        ProvidedMaximumNotSufficientForSwap,
        /// The path is not supported, or its converter cannot price the swap, e.g. because no
        /// exchange rate is set.
        InvalidPath,
    }

    #[pallet::hooks]
    impl<T: Config> Hooks<BlockNumberFor<T>> for Pallet<T> {
        fn integrity_test() {
            assert!(
                T::BurnedEnergySessionsCount::get() > 0,
                "BurnedEnergySessionsCount must be non-zero"
            );

            for path in T::AssetConverter::paths() {
                assert!(
                    Self::swap_fee(&path) < FEE_DENOMINATOR,
                    "swap fee for {path:?} must be below {FEE_DENOMINATOR}"
                );
            }
        }
    }

    /// Pallet's callable functions.
    #[pallet::call]
    impl<T: Config> Pallet<T> {
        /// Swap the exact amount of input asset into output asset.
        #[pallet::call_index(0)]
        #[pallet::weight(Weight::from_parts(200_000_000, 20000))]
        pub fn swap_exact_tokens_for_tokens(
            origin: OriginFor<T>,
            recipient: T::AccountId,
            path: (T::AssetKind, T::AssetKind),
            amount_in: T::Balance,
            amount_out_min: Option<T::Balance>,
            keep_alive: bool,
        ) -> DispatchResult {
            let sender = ensure_signed(origin)?;

            Self::do_swap_exact_tokens_for_tokens(
                sender,
                recipient,
                path,
                amount_in,
                amount_out_min,
                keep_alive,
            )
            .map(|_| ())
        }

        /// Swap any amount of input asset to get the exact amount of output asset.
        #[pallet::call_index(1)]
        #[pallet::weight(Weight::from_parts(200_000_000, 20000))]
        pub fn swap_tokens_for_exact_tokens(
            origin: OriginFor<T>,
            recipient: T::AccountId,
            path: (T::AssetKind, T::AssetKind),
            amount_out: T::Balance,
            amount_in_max: Option<T::Balance>,
            keep_alive: bool,
        ) -> DispatchResult {
            let sender = ensure_signed(origin)?;

            Self::do_swap_tokens_for_exact_tokens(
                sender,
                recipient,
                path,
                amount_out,
                amount_in_max,
                keep_alive,
            )
            .map(|_| ())
        }

        /// Add liquidity to the energy broker.
        #[pallet::call_index(10)]
        #[pallet::weight(Weight::from_parts(200_000_000, 20000))]
        pub fn force_add_liquidity(
            origin: OriginFor<T>,
            source: AccountIdLookupOf<T>,
            asset: T::AssetKind,
            amount: T::Balance,
            keep_alive: bool,
        ) -> DispatchResult {
            T::ManageOrigin::ensure_origin(origin)?;
            ensure!(!amount.is_zero(), Error::<T>::ZeroAmount);

            let source = T::Lookup::lookup(source)?;
            let preservation = match keep_alive {
                true => Preserve,
                false => Expendable,
            };

            T::Assets::transfer(asset.clone(), &source, &Self::account_id(), amount, preservation)?;

            Self::deposit_event(Event::LiquidityAdded { source, asset, amount });

            Ok(())
        }

        /// Override the energy capacity, starting from the next session.
        ///
        /// `Some(amount)` sets the capacity to `amount`, which must be non-zero; `None` removes the
        /// override, so the capacity is derived from the energy burned in the last
        /// `BurnedEnergySessionsCount` sessions.
        #[pallet::call_index(11)]
        #[pallet::weight(T::DbWeight::get().writes(1))]
        pub fn force_set_capacity(
            origin: OriginFor<T>,
            amount: Option<T::Balance>,
        ) -> DispatchResult {
            T::ManageOrigin::ensure_origin(origin)?;
            ensure!(amount != Some(Zero::zero()), Error::<T>::ZeroAmount);

            EnergyCapacityOverride::<T>::set(amount);
            Self::deposit_event(Event::EnergyCapacityForceSet { amount });

            Ok(())
        }
    }

    impl<T: Config> Pallet<T> {
        /// The account ID of the energy broker.
        pub fn account_id() -> T::AccountId {
            const ID: PalletId = PalletId(*b"energybr");
            AccountIdConversion::<T::AccountId>::into_account_truncating(&ID)
        }

        /// Returns the swap fee for a given swap path.
        pub fn swap_fee(path: &(T::AssetKind, T::AssetKind)) -> u32 {
            T::AssetConverter::swap_fee(path).unwrap_or_else(T::SwapFee::get)
        }

        /// The rate of `path`, or `None` if the path can't be priced: it is unsupported, has no
        /// rate, or has a zero rate, at which no input buys anything.
        fn conversion_rate(path: &(T::AssetKind, T::AssetKind)) -> Option<FixedU128> {
            T::AssetConverter::conversion_rate(path).filter(|rate| !rate.is_zero())
        }

        /// The maximum amount of the output asset that `path` can supply, whatever its rate.
        ///
        /// Zero on an unsupported path, otherwise the path converter's
        /// [`FixedPathAssetConverter::reducible_balance`].
        pub fn liquidity(path: &(T::AssetKind, T::AssetKind)) -> T::Balance {
            T::AssetConverter::reducible_balance(path, &Self::account_id())
        }

        /// The maximum amount of the output asset that a swap along `path` can currently supply.
        ///
        /// [`Self::liquidity`] of `path`, or `None` if the path can't be priced, an unsupported
        /// path included.
        pub fn max_amount_out(path: &(T::AssetKind, T::AssetKind)) -> Option<T::Balance> {
            Self::conversion_rate(path)?;
            Some(Self::liquidity(path))
        }

        /// The largest input along `path` whose output stays within [`Self::max_amount_out`].
        ///
        /// If `include_fee` is `true`, the input includes the path's swap fee. `None` if the path
        /// can't be priced, an unsupported path included. Otherwise zero if no input within the
        /// limit buys anything, as when the path can supply nothing, and `Balance::max_value()` if
        /// every input fits, such as on a path that mints its output.
        pub fn max_amount_in(
            path: &(T::AssetKind, T::AssetKind),
            include_fee: bool,
        ) -> Option<T::Balance> {
            let max_amount_out = Self::max_amount_out(path)?;

            if max_amount_out.is_zero() {
                return Some(Zero::zero());
            }

            // `get_amount_in(max_amount_out + 1)` is the smallest input that buys more than
            // `max_amount_out`. The output doesn't drop as the input grows, so every smaller input
            // fits, and the largest of them is one unit less.
            let amount_in = match max_amount_out.checked_add(&One::one()) {
                Some(above_limit) => match Self::get_amount_in(above_limit, path, include_fee) {
                    Ok(amount_in) => amount_in.saturating_sub(One::one()),
                    // The smallest input that buys more than `max_amount_out` doesn't fit in
                    // `Balance`, so every input fits.
                    Err(Error::<T>::Overflow) => T::Balance::max_value(),
                    Err(error) => {
                        defensive!(
                            error,
                            "`max_amount_out` found a rate and the amount isn't zero"
                        );
                        return None;
                    },
                },
                // `FixedPathAssetConverter` requires an unbounded path to convert any input without
                // overflow, and no output can exceed the largest balance, so every input fits.
                None => T::Balance::max_value(),
            };

            // Rounding can leave even the largest input within the limit buying nothing, and then
            // every smaller one buys nothing too.
            match Self::get_amount_out(amount_in, path, include_fee) {
                Err(Error::<T>::ZeroAmount) => Some(Zero::zero()),
                _ => Some(amount_in),
            }
        }

        /// The output amount for `amount_in` along `path`, rounded down.
        ///
        /// If `include_fee` is `true`, the path's swap fee is deducted from `amount_in` first.
        /// Liquidity is not checked: the output may exceed [`Self::max_amount_out`].
        pub fn get_amount_out(
            amount_in: T::Balance,
            path: &(T::AssetKind, T::AssetKind),
            include_fee: bool,
        ) -> Result<T::Balance, Error<T>> {
            Self::get_amount_out_and_fee(amount_in, path, include_fee)
                .map(|(amount_out, _)| amount_out)
        }

        /// The smallest input for which [`Self::get_amount_out`] gives at least `amount_out` along
        /// `path`.
        ///
        /// If `include_fee` is `true`, the path's swap fee is added on top. Liquidity is not
        /// checked: `amount_out` may exceed [`Self::max_amount_out`].
        pub fn get_amount_in(
            amount_out: T::Balance,
            path: &(T::AssetKind, T::AssetKind),
            include_fee: bool,
        ) -> Result<T::Balance, Error<T>> {
            Self::get_amount_in_and_fee(amount_out, path, include_fee)
                .map(|(amount_in, _)| amount_in)
        }

        /// Calculates amount out.
        ///
        /// Given an input amount and swap path, returns the output amount
        /// of the other asset and the swap fee amount.
        pub(crate) fn get_amount_out_and_fee(
            amount_in: T::Balance,
            path: &(T::AssetKind, T::AssetKind),
            include_fee: bool,
        ) -> Result<(T::Balance, T::Balance), Error<T>> {
            ensure!(amount_in > Zero::zero(), Error::<T>::ZeroAmount);

            let exchange_in = if include_fee {
                Self::to_amount_with_fee_deducted(amount_in, Self::swap_fee(path))?
            } else {
                amount_in
            };
            let fee = amount_in.saturating_sub(exchange_in);

            let rate = T::AssetConverter::conversion_rate(path).ok_or(Error::<T>::InvalidPath)?;
            let amount_out = rate.checked_mul_int(exchange_in).ok_or(Error::<T>::Overflow)?;

            ensure!(amount_out > Zero::zero(), Error::<T>::ZeroAmount);

            Ok((amount_out, fee))
        }

        /// Calculates amount in.
        ///
        /// Given an output amount and swap path, returns the input amount
        /// of the other asset and the swap fee amount.
        pub(crate) fn get_amount_in_and_fee(
            amount_out: T::Balance,
            path: &(T::AssetKind, T::AssetKind),
            include_fee: bool,
        ) -> Result<(T::Balance, T::Balance), Error<T>> {
            ensure!(amount_out > Zero::zero(), Error::<T>::ZeroAmount);

            let rate = Self::conversion_rate(path).ok_or(Error::<T>::InvalidPath)?;

            // Rounds up to the smallest input that `rate` converts to at least `amount_out`.
            let exchange_in = multiply_by_rational_with_rounding(
                amount_out.unique_saturated_into(),
                FixedU128::DIV,
                rate.into_inner(),
                Rounding::Up,
            )
            .and_then(|amount| T::Balance::try_from(amount).ok())
            .ok_or(Error::<T>::Overflow)?;

            let amount_in = if include_fee {
                Self::to_amount_with_fee_included(exchange_in, Self::swap_fee(path))?
            } else {
                exchange_in
            };
            let fee = amount_in.saturating_sub(exchange_in);

            Ok((amount_in, fee))
        }

        pub(crate) fn do_swap_exact_tokens_for_tokens(
            sender: T::AccountId,
            recipient: T::AccountId,
            path: (T::AssetKind, T::AssetKind),
            amount_in: T::Balance,
            amount_out_min: Option<T::Balance>,
            keep_alive: bool,
        ) -> Result<T::Balance, DispatchError> {
            let include_fee = !T::FeelessAccounts::contains(&sender);
            let (amount_out, fee) = Self::get_amount_out_and_fee(amount_in, &path, include_fee)?;

            if let Some(amount_out_min) = amount_out_min {
                ensure!(
                    amount_out >= amount_out_min,
                    Error::<T>::ProvidedMinimumNotSufficientForSwap
                );
            }

            Self::do_swap(&sender, &recipient, &path, (amount_in, amount_out), fee, keep_alive)?;

            Self::deposit_event(Event::SwapExecuted {
                who: sender,
                recipient,
                path,
                amount_in,
                amount_out,
            });

            Ok(amount_out)
        }

        pub(crate) fn do_swap_tokens_for_exact_tokens(
            sender: T::AccountId,
            recipient: T::AccountId,
            path: (T::AssetKind, T::AssetKind),
            amount_out: T::Balance,
            amount_in_max: Option<T::Balance>,
            keep_alive: bool,
        ) -> Result<T::Balance, DispatchError> {
            let include_fee = !T::FeelessAccounts::contains(&sender);
            let (amount_in, fee) = Self::get_amount_in_and_fee(amount_out, &path, include_fee)?;

            if let Some(amount_in_max) = amount_in_max {
                ensure!(
                    amount_in <= amount_in_max,
                    Error::<T>::ProvidedMaximumNotSufficientForSwap
                );
            }

            Self::do_swap(&sender, &recipient, &path, (amount_in, amount_out), fee, keep_alive)?;

            Self::deposit_event(Event::SwapExecuted {
                who: sender,
                recipient,
                path,
                amount_in,
                amount_out,
            });

            Ok(amount_in)
        }

        fn do_swap(
            sender: &T::AccountId,
            recipient: &T::AccountId,
            path: &(T::AssetKind, T::AssetKind),
            amounts: (T::Balance, T::Balance),
            fee_part: T::Balance,
            keep_alive: bool,
        ) -> DispatchResult {
            let (asset_in, _) = path;
            let (amount_in, amount_out) = amounts;

            let broker_account = Self::account_id();

            let preservation = match keep_alive {
                true => Preserve,
                false => Expendable,
            };

            if preservation == Preserve {
                let free =
                    T::Assets::reducible_balance(asset_in.clone(), sender, preservation, Polite);
                ensure!(free >= amount_in, TokenError::NotExpendable);
            }

            let liquidity = Self::liquidity(path);
            ensure!(liquidity >= amount_out, Error::<T>::InsufficientLiquidity);

            let energy_before_input = T::Assets::balance(T::EnergyAsset::get(), &broker_account);

            // transfer from the sender to the broker
            let mut credit_in = T::Assets::withdraw(
                asset_in.clone(),
                sender,
                amount_in,
                Exact,
                preservation,
                Polite,
            )?;

            T::SwapFeeTarget::on_unbalanced(credit_in.extract(fee_part));

            T::AssetConverter::resolve(path, &broker_account, credit_in)
                .map_err(|_| Error::<T>::DepositFailed)?;

            // before the payout below, so the sale counts only what the converter just deposited.
            let energy_deposited = T::Assets::balance(T::EnergyAsset::get(), &broker_account)
                .saturating_sub(energy_before_input);

            // transfer from the broker to the recipient; can only fail if a converter reported more
            // than it can supply
            let credit_out = T::AssetConverter::withdraw(path, &broker_account, amount_out)
                .map_err(|_| Error::<T>::InsufficientLiquidity)?;

            // Unlike `resolve`, `deposit` reports why the recipient cannot take the output.
            let debt = T::Assets::deposit(credit_out.asset(), recipient, credit_out.peek(), Exact)?;
            let _ = credit_out.offset(debt);

            if !energy_deposited.is_zero() {
                Self::burn_surplus_energy(&broker_account);

                T::OnEnergySell::on_energy_sell(energy_deposited, amount_out);
            }

            Ok(())
        }

        fn to_amount_with_fee_deducted(
            amount: T::Balance,
            fee: u32,
        ) -> Result<T::Balance, Error<T>> {
            let exchange_share = FEE_DENOMINATOR.checked_sub(fee).ok_or(Error::<T>::Overflow)?;

            T::HigherPrecisionBalance::from(amount)
                .checked_mul(&T::HigherPrecisionBalance::from(exchange_share))
                .ok_or(Error::<T>::Overflow)?
                .checked_div(&T::HigherPrecisionBalance::from(FEE_DENOMINATOR))
                .ok_or(Error::<T>::Overflow)?
                .try_into()
                .map_err(|_| Error::<T>::Overflow)
        }

        fn to_amount_with_fee_included(
            amount: T::Balance,
            fee: u32,
        ) -> Result<T::Balance, Error<T>> {
            let exchange_share = FEE_DENOMINATOR.checked_sub(fee).ok_or(Error::<T>::Overflow)?;

            // Rounds up to the smallest input from which `to_amount_with_fee_deducted` leaves at
            // least `amount`.
            T::HigherPrecisionBalance::from(amount)
                .checked_mul(&T::HigherPrecisionBalance::from(FEE_DENOMINATOR))
                .ok_or(Error::<T>::Overflow)?
                .checked_add(&T::HigherPrecisionBalance::from(exchange_share.saturating_sub(1)))
                .ok_or(Error::<T>::Overflow)?
                .checked_div(&T::HigherPrecisionBalance::from(exchange_share))
                .ok_or(Error::<T>::Overflow)?
                .try_into()
                .map_err(|_| Error::<T>::Overflow)
        }

        pub(crate) fn burn_surplus_energy(broker_account: &T::AccountId) {
            let burn_amount = T::Assets::balance(T::EnergyAsset::get(), broker_account)
                .saturating_sub(EnergyCapacity::<T>::get());

            if burn_amount > Zero::zero() {
                let res = T::Assets::burn_from(
                    T::EnergyAsset::get(),
                    broker_account,
                    burn_amount,
                    Preserve,
                    BestEffort,
                    Polite,
                );

                if let Some(amount) = res.ok().filter(|amount| !amount.is_zero()) {
                    Self::deposit_event(Event::EnergyBurned { amount });
                }
            }
        }
    }
}

impl<T: Config> QuotePrice for Pallet<T> {
    type Balance = T::Balance;
    type AssetKind = T::AssetKind;

    fn quote_price_tokens_for_exact_tokens(
        asset1: Self::AssetKind,
        asset2: Self::AssetKind,
        amount_out: Self::Balance,
        include_fee: bool,
    ) -> Option<Self::Balance> {
        let path = (asset1, asset2);
        let amount_in = Self::get_amount_in(amount_out, &path, include_fee).ok()?;
        let max_amount_out = Self::max_amount_out(&path)?;
        (amount_out <= max_amount_out).then_some(amount_in)
    }

    fn quote_price_exact_tokens_for_tokens(
        asset1: Self::AssetKind,
        asset2: Self::AssetKind,
        amount_in: Self::Balance,
        include_fee: bool,
    ) -> Option<Self::Balance> {
        let path = (asset1, asset2);
        let amount_out = Self::get_amount_out(amount_in, &path, include_fee).ok()?;
        let max_amount_out = Self::max_amount_out(&path)?;
        (amount_out <= max_amount_out).then_some(amount_out)
    }
}

impl<T: Config> MaxAmountOut for Pallet<T> {
    fn max_amount_out(asset1: Self::AssetKind, asset2: Self::AssetKind) -> Option<Self::Balance> {
        // Calls the inherent function.
        Self::max_amount_out(&(asset1, asset2))
    }
}

impl<T: Config> Swap<T::AccountId> for Pallet<T> {
    type Balance = T::Balance;
    type AssetKind = T::AssetKind;

    fn max_path_len() -> u32 {
        2
    }

    fn swap_exact_tokens_for_tokens(
        sender: T::AccountId,
        path: Vec<Self::AssetKind>,
        amount_in: Self::Balance,
        amount_out_min: Option<Self::Balance>,
        send_to: T::AccountId,
        keep_alive: bool,
    ) -> Result<Self::Balance, DispatchError> {
        if let Ok([asset_in, asset_out]) = <[T::AssetKind; 2]>::try_from(path) {
            with_storage_layer(|| {
                Self::do_swap_exact_tokens_for_tokens(
                    sender,
                    send_to,
                    (asset_in, asset_out),
                    amount_in,
                    amount_out_min,
                    keep_alive,
                )
            })
        } else {
            Err(Error::<T>::InvalidPath.into())
        }
    }

    fn swap_tokens_for_exact_tokens(
        sender: T::AccountId,
        path: Vec<Self::AssetKind>,
        amount_out: Self::Balance,
        amount_in_max: Option<Self::Balance>,
        send_to: T::AccountId,
        keep_alive: bool,
    ) -> Result<Self::Balance, DispatchError> {
        if let Ok([asset_in, asset_out]) = <[T::AssetKind; 2]>::try_from(path) {
            with_storage_layer(|| {
                Self::do_swap_tokens_for_exact_tokens(
                    sender,
                    send_to,
                    (asset_in, asset_out),
                    amount_out,
                    amount_in_max,
                    keep_alive,
                )
            })
        } else {
            Err(Error::<T>::InvalidPath.into())
        }
    }
}

impl<T: Config> OnEnergyBurn<T::Balance> for Pallet<T> {
    fn on_energy_burn(amount: T::Balance) {
        SessionEnergyBurn::<T>::mutate(|total| total.saturating_accrue(amount));
    }
}

impl<T: Config> OnSessionChange for Pallet<T> {
    fn on_new_session(index: SessionIndex) {
        let burned = SessionEnergyBurn::<T>::take();
        if let Some(index) = index.checked_sub(1) {
            EnergyBurn::<T>::insert(index, burned);
            TotalEnergyBurn::<T>::mutate(|total| total.saturating_accrue(burned));
        }

        let window = T::BurnedEnergySessionsCount::get();
        if let Some(index) = index.checked_sub(window.saturating_add(1)) {
            if let Some(old_burned) = EnergyBurn::<T>::take(index) {
                TotalEnergyBurn::<T>::mutate(|total| total.saturating_reduce(old_burned));
            }
        }

        let capacity = EnergyCapacityOverride::<T>::get().unwrap_or_else(TotalEnergyBurn::<T>::get);

        if !capacity.is_zero() {
            EnergyCapacity::<T>::put(capacity);
            Self::deposit_event(Event::EnergyCapacityUpdated { amount: capacity });

            Self::burn_surplus_energy(&Self::account_id());
        }
    }
}

impl<T: Config> Warehouse<T::Balance> for Pallet<T> {
    fn current_amount() -> T::Balance {
        T::Assets::balance(T::EnergyAsset::get(), &Self::account_id())
    }

    fn max_capacity() -> T::Balance {
        EnergyCapacity::<T>::get()
    }
}
