use crate::{
    dynamic_params::treasury::{
        FeeRecyclingBaseRate, FeeRecyclingScalingFactor, TreasuryTargetBalance,
    },
    energy::{EnergyToNativeExchange, LiquidEnergyToNativeExchange, StaticEnergyToNativeExchange},
    AccountId, Balance, Balances, BlockNumber, Bounties, CouncilCollective, EnergyAsset,
    LiquidEnergyAsset, NativeAndAssets, NativeAsset, NativeOrAssetId, RootOrCouncilMoreThan,
    Runtime, RuntimeEvent, StaticEnergyAsset, System, TechnicalCollective, Treasury,
    TreasuryExtension, DAYS, MICRO_VTRS, MINUTES, NANO_VTRS, PICO_VTRS, UNITS, VNRG,
};
use frame_support::{
    parameter_types,
    traits::{
        tokens::{
            pay::{PayAssetFromAccount, PayFromAccount},
            UnityAssetBalanceConversion, UnityOrOuterConversion,
        },
        Currency, EitherOf, EitherOfDiverse, Equals, OnUnbalanced,
    },
    PalletId,
};
use frame_system::{EnsureRoot, EnsureWithSuccess};
use pallet_treasury::NegativeImbalanceOf;
use polkadot_runtime_common::prod_or_fast;
use sp_runtime::{
    traits::{AccountIdConversion, IdentityLookup},
    Permill,
};

pub struct TreasuryAccountId<R, I: 'static = ()>(sp_std::marker::PhantomData<(R, I)>);
impl<R, I> sp_runtime::traits::TypedGet for TreasuryAccountId<R, I>
where
    R: pallet_treasury::Config<I>,
{
    type Type = <R as frame_system::Config>::AccountId;
    fn get() -> Self::Type {
        <pallet_treasury::Pallet<R, I>>::account_id()
    }
}

parameter_types! {
    pub SpendPeriod: BlockNumber = prod_or_fast!(24 * DAYS, 1 * DAYS, "VITREUS_SPEND_PERIOD");
    pub const Burn: Permill = Permill::from_percent(0);
    pub const TreasuryPalletId: PalletId = PalletId(*b"py/trsry");
    pub const PayoutSpendPeriod: BlockNumber = 30 * DAYS;
    pub const MaxApprovals: u32 = 100;
    pub const RootSpendOriginMaxAmount: Balance = Balance::MAX;
    pub const CouncilSpendOriginMaxAmount: Balance = 500_000 * UNITS;
}

impl pallet_treasury::Config for Runtime {
    type PalletId = TreasuryPalletId;
    type Currency = Balances;
    type RejectOrigin = RootOrCouncilMoreThan<1, 2>;
    type RuntimeEvent = RuntimeEvent;
    type SpendPeriod = SpendPeriod;
    type Burn = Burn;
    type BurnDestination = ();
    type MaxApprovals = MaxApprovals;
    type WeightInfo = pallet_treasury::weights::SubstrateWeight<Runtime>;
    type SpendFunds = (Bounties, TreasuryExtension);
    type SpendOrigin = EitherOf<
        frame_system::EnsureRootWithSuccess<AccountId, RootSpendOriginMaxAmount>,
        EnsureWithSuccess<
            pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 3, 5>,
            AccountId,
            CouncilSpendOriginMaxAmount,
        >,
    >;
    type AssetKind = ();
    type Beneficiary = AccountId;
    type BeneficiaryLookup = IdentityLookup<Self::Beneficiary>;
    type Paymaster = PayFromAccount<Balances, TreasuryAccountId<Runtime>>;
    type BalanceConverter = UnityAssetBalanceConversion;
    type PayoutPeriod = PayoutSpendPeriod;
    type BlockNumberProvider = System;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = TreasuryBenchmarkHelper;
}

/// Benchmark args for both treasuries: `()` needs `FromEntropy`, which `AccountId20` /
/// `NativeOrAssetId` lack. Always uses the native asset kind.
#[cfg(feature = "runtime-benchmarks")]
pub struct TreasuryBenchmarkHelper;
#[cfg(feature = "runtime-benchmarks")]
impl pallet_treasury::ArgumentsFactory<(), AccountId> for TreasuryBenchmarkHelper {
    fn create_asset_kind(_seed: u32) {}
    fn create_beneficiary(seed: [u8; 32]) -> AccountId {
        let mut id = [0u8; 20];
        id.copy_from_slice(&seed[..20]);
        AccountId::from(id)
    }
}
#[cfg(feature = "runtime-benchmarks")]
impl pallet_treasury::ArgumentsFactory<NativeOrAssetId, AccountId> for TreasuryBenchmarkHelper {
    fn create_asset_kind(_seed: u32) -> NativeOrAssetId {
        NativeOrAssetId::Native
    }
    fn create_beneficiary(seed: [u8; 32]) -> AccountId {
        <Self as pallet_treasury::ArgumentsFactory<(), AccountId>>::create_beneficiary(seed)
    }
}

parameter_types! {
    pub const TechnicalCommitteeTreasuryPalletId: PalletId = PalletId(*b"py/tctsr");
    pub const TechnicalCommitteeSpendOriginMaxAmount: Balance = 1_000_000 * UNITS;
}

pub type TechnicalCommitteeTreasury = pallet_treasury::Instance1;
impl pallet_treasury::Config<TechnicalCommitteeTreasury> for Runtime {
    type Currency = Balances;
    type RejectOrigin = EitherOfDiverse<
        EnsureRoot<AccountId>,
        pallet_collective::EnsureProportionMoreThan<AccountId, TechnicalCollective, 1, 2>,
    >;
    type RuntimeEvent = RuntimeEvent;
    type SpendPeriod = SpendPeriod;
    type Burn = Burn;
    type PalletId = TechnicalCommitteeTreasuryPalletId;
    type BurnDestination = ();
    type WeightInfo = pallet_treasury::weights::SubstrateWeight<Runtime>;
    type SpendFunds = ();
    type MaxApprovals = MaxApprovals;
    type SpendOrigin = EitherOf<
        frame_system::EnsureRootWithSuccess<AccountId, RootSpendOriginMaxAmount>,
        EnsureWithSuccess<
            pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, 2, 3>,
            AccountId,
            TechnicalCommitteeSpendOriginMaxAmount,
        >,
    >;
    type AssetKind = NativeOrAssetId;
    type Beneficiary = AccountId;
    type BeneficiaryLookup = IdentityLookup<Self::Beneficiary>;
    type Paymaster = PayAssetFromAccount<
        NativeAndAssets,
        TreasuryAccountId<Runtime, TechnicalCommitteeTreasury>,
    >;
    type BalanceConverter = UnityOrOuterConversion<
        Equals<NativeAsset>,
        pallet_dynamic_energy::DynamicEnergyConversion<Runtime, Equals<VNRG>>,
    >;
    type PayoutPeriod = PayoutSpendPeriod;
    type BlockNumberProvider = System;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = TreasuryBenchmarkHelper;
}

parameter_types! {
    pub const SpendThreshold: Permill = prod_or_fast!(Permill::from_percent(10), Permill::from_percent(1));
    pub const StakingRewardsPalletId: PalletId = PalletId(*b"stknrwrd");
}

pub struct StakingRewardsSink;

impl OnUnbalanced<NegativeImbalanceOf<Runtime>> for StakingRewardsSink {
    fn on_nonzero_unbalanced(amount: NegativeImbalanceOf<Runtime>) {
        let staking_rewards_address: AccountId =
            StakingRewardsPalletId::get().into_account_truncating();
        Balances::resolve_creating(&staking_rewards_address, amount);
    }
}

impl pallet_treasury_extension::Config for Runtime {
    type EnergyAsset = EnergyAsset;
    type StaticEnergyAsset = StaticEnergyAsset;
    type LiquidEnergyAsset = LiquidEnergyAsset;
    type EnergyExchange = EnergyToNativeExchange;
    type StaticEnergyExchange = StaticEnergyToNativeExchange;
    type LiquidEnergyExchange = LiquidEnergyToNativeExchange;
    type SpendThreshold = SpendThreshold;
    type OnRecycled = StakingRewardsSink;
    type TreasuryTargetBalance = TreasuryTargetBalance;
    type FeeRecyclingBaseRate = FeeRecyclingBaseRate;
    type FeeRecyclingScalingFactor = FeeRecyclingScalingFactor;
    type WeightInfo = pallet_treasury_extension::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const BountyDepositBase: Balance = 10 * NANO_VTRS;
    pub BountyDepositPayoutDelay: BlockNumber = prod_or_fast!(8 * DAYS, 6 * MINUTES, "VITREUS_BOUNTY_DELAY");
    pub BountyUpdatePeriod: BlockNumber = prod_or_fast!(90 * DAYS, 40 * MINUTES, "VITREUS_BOUNTY_UPDATE_PERIOD");
    pub const DataDepositPerByte: Balance = 100 * PICO_VTRS;
    pub const MaximumReasonLength: u32 = 16384;
    pub const CuratorDepositMultiplier: Permill = Permill::from_percent(50);
    pub const CuratorDepositMin: Balance = 100 * NANO_VTRS;
    pub const CuratorDepositMax: Balance = 2 * MICRO_VTRS;
    pub const BountyValueMinimum: Balance = 100 * NANO_VTRS;
}

impl pallet_bounties::Config for Runtime {
    type BountyDepositBase = BountyDepositBase;
    type BountyDepositPayoutDelay = BountyDepositPayoutDelay;
    type BountyUpdatePeriod = BountyUpdatePeriod;
    type CuratorDepositMultiplier = CuratorDepositMultiplier;
    type CuratorDepositMax = CuratorDepositMax;
    type CuratorDepositMin = CuratorDepositMin;
    type BountyValueMinimum = BountyValueMinimum;
    type DataDepositPerByte = DataDepositPerByte;
    type RuntimeEvent = RuntimeEvent;
    type MaximumReasonLength = MaximumReasonLength;
    type WeightInfo = pallet_bounties::weights::SubstrateWeight<Runtime>;
    type ChildBountyManager = ();
    type OnSlash = Treasury;
}
