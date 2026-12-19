use super::*;
use frame_benchmarking::v2::*;
use frame_support::traits::{
    tokens::{DepositConsequence, Provenance},
    EnsureOrigin,
};
use frame_system::RawOrigin;

/// Chooses the swap path and the liquidity asset for the benchmarks of this pallet.
pub trait BenchmarkHelper<AssetKind> {
    /// The path whose swap costs the most, for the swap benchmarks.
    ///
    /// Its converter prepares the state for the swap in
    /// [`FixedPathAssetConverter::ensure_successful`].
    fn swap_path() -> (AssetKind, AssetKind);

    /// The asset the broker is topped up with, for the benchmark of
    /// [`Pallet::force_add_liquidity`].
    fn liquidity_asset() -> AssetKind;
}

struct SwapSetup<T: Config> {
    sender: T::AccountId,
    recipient: T::AccountId,
    path: (T::AssetKind, T::AssetKind),
    amount_in: T::Balance,
    amount_out: T::Balance,
}

fn assert_last_event<T: Config>(event: <T as frame_system::Config>::RuntimeEvent) {
    frame_system::Pallet::<T>::assert_last_event(event);
}

/// Mints `amount` of `asset` to `who`, also when `asset` isn't sufficient and `who` holds nothing
/// else.
fn fund<T: Config>(
    who: &T::AccountId,
    asset: T::AssetKind,
    amount: T::Balance,
) -> Result<(), DispatchError> {
    // The provider stands in for the native balance of a real account. One for an asset that
    // provides by itself would keep the account alive and hide the branch that removes it.
    if T::Assets::can_deposit(asset.clone(), who, amount, Provenance::Minted)
        == DepositConsequence::CannotCreate
    {
        frame_system::Pallet::<T>::inc_providers(who);
    }
    T::Assets::mint_into(asset, who, amount)?;
    Ok(())
}

/// Prepares a swap along [`BenchmarkHelper::swap_path`] in its most expensive case.
///
/// The sender pays the fee and, with `keep_alive: false`, spends its whole balance of the input
/// asset. The recipient has no account yet. The broker already holds its energy capacity, so the
/// energy the swap credits to the broker is burned.
fn setup_swap<T: Config>() -> Result<SwapSetup<T>, DispatchError> {
    let path = T::BenchmarkHelper::swap_path();
    T::AssetConverter::ensure_successful(&path);
    let (asset_in, asset_out) = path.clone();

    // Rounding can make an input buy more than asked. The input that `get_amount_in` gives for
    // the output of another input buys exactly that output, so `swap_exact_tokens_for_tokens` and
    // `swap_tokens_for_exact_tokens` move the same amounts.
    let amount_out = Pallet::<T>::get_amount_out(
        Pallet::<T>::get_amount_in(T::Assets::minimum_balance(asset_out.clone()), &path, true)?,
        &path,
        true,
    )?;
    let amount_in = Pallet::<T>::get_amount_in(amount_out, &path, true)?;

    let sender: T::AccountId = whitelisted_caller();
    fund::<T>(&sender, asset_in, amount_in)?;

    let broker = Pallet::<T>::account_id();
    // For the converters that pay the output out of the broker's balance, which keeps its minimum.
    fund::<T>(
        &broker,
        asset_out.clone(),
        amount_out.saturating_add(T::Assets::minimum_balance(asset_out)),
    )?;
    // Sales and burns preserve the broker's energy account, so the energy the swap credits
    // lands on an existing account.
    let energy = T::EnergyAsset::get();
    fund::<T>(&broker, energy.clone(), T::Assets::minimum_balance(energy.clone()))?;
    EnergyCapacity::<T>::put(T::Assets::balance(energy, &broker));

    Ok(SwapSetup { sender, recipient: account("recipient", 0, 0), path, amount_in, amount_out })
}

/// Checks that the swap prepared by [`setup_swap`] ran and took the branches it was prepared for.
fn assert_swap_executed<T: Config>(swap: SwapSetup<T>)
where
    <T as frame_system::Config>::RuntimeEvent: TryInto<Event<T>>,
{
    let SwapSetup { sender, recipient, path, amount_in, amount_out } = swap;
    let (asset_in, asset_out) = path.clone();

    assert!(T::Assets::balance(asset_in, &sender).is_zero());
    assert_eq!(T::Assets::balance(asset_out, &recipient), amount_out);
    assert_eq!(
        T::Assets::balance(T::EnergyAsset::get(), &Pallet::<T>::account_id()),
        EnergyCapacity::<T>::get()
    );
    // The check above also passes on a path that credits no energy, so the event shows that the
    // burn ran.
    assert!(frame_system::Pallet::<T>::events()
        .into_iter()
        .filter_map(|record| TryInto::<Event<T>>::try_into(record.event).ok())
        .any(|event| matches!(event, Event::EnergyBurned { .. })));
    assert_last_event::<T>(
        Event::SwapExecuted { who: sender, recipient, path, amount_in, amount_out }.into(),
    );
}

#[benchmarks(where <T as frame_system::Config>::RuntimeEvent: TryInto<Event<T>>)]
mod benchmarks {
    use super::*;

    #[benchmark]
    fn swap_exact_tokens_for_tokens() -> Result<(), BenchmarkError> {
        let swap = setup_swap::<T>()?;

        #[extrinsic_call]
        _(
            RawOrigin::Signed(swap.sender.clone()),
            swap.recipient.clone(),
            swap.path.clone(),
            swap.amount_in,
            Some(swap.amount_out),
            false,
        );

        assert_swap_executed::<T>(swap);

        Ok(())
    }

    #[benchmark]
    fn swap_tokens_for_exact_tokens() -> Result<(), BenchmarkError> {
        let swap = setup_swap::<T>()?;

        #[extrinsic_call]
        _(
            RawOrigin::Signed(swap.sender.clone()),
            swap.recipient.clone(),
            swap.path.clone(),
            swap.amount_out,
            Some(swap.amount_in),
            false,
        );

        assert_swap_executed::<T>(swap);

        Ok(())
    }

    #[benchmark]
    fn force_add_liquidity() -> Result<(), BenchmarkError> {
        let origin =
            T::ManageOrigin::try_successful_origin().map_err(|_| BenchmarkError::Weightless)?;
        let asset = T::BenchmarkHelper::liquidity_asset();
        let amount = T::Assets::minimum_balance(asset.clone());
        // The source gives its whole balance, so the transfer also removes its account of the
        // asset. The broker already holds some of the asset, since it pays swaps out of it.
        let source: T::AccountId = account("source", 0, 0);
        fund::<T>(&source, asset.clone(), amount)?;
        let broker = Pallet::<T>::account_id();
        fund::<T>(&broker, asset.clone(), amount)?;
        let liquidity = T::Assets::balance(asset.clone(), &broker);

        #[extrinsic_call]
        _(
            origin as T::RuntimeOrigin,
            T::Lookup::unlookup(source.clone()),
            asset.clone(),
            amount,
            false,
        );

        assert!(T::Assets::balance(asset.clone(), &source).is_zero());
        assert_eq!(T::Assets::balance(asset.clone(), &broker), liquidity.saturating_add(amount));
        assert_last_event::<T>(Event::LiquidityAdded { source, asset, amount }.into());

        Ok(())
    }

    #[benchmark]
    fn force_set_capacity() -> Result<(), BenchmarkError> {
        let origin =
            T::ManageOrigin::try_successful_origin().map_err(|_| BenchmarkError::Weightless)?;
        let amount = Some(One::one());

        #[extrinsic_call]
        _(origin as T::RuntimeOrigin, amount);

        assert_eq!(EnergyCapacityOverride::<T>::get(), amount);
        assert_last_event::<T>(Event::EnergyCapacityForceSet { amount }.into());

        Ok(())
    }

    impl_benchmark_test_suite!(Pallet, crate::mock::new_test_ext(), crate::mock::Test);
}
