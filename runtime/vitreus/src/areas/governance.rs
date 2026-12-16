use crate::{
    energy::{EnergyToNativeExchange, LiquidEnergyToNativeExchange, StaticEnergyToNativeExchange},
    AccountId, Balance, Balances, BlockNumber, BlockWeights, Bounties, Council, DemocracyExtension,
    EnergyAsset, LiquidEnergyAsset, MoreThanHalfCouncil, NativeAndAssets, NativeAsset,
    NativeOrAssetId, OriginCaller, Preimage, Runtime, RuntimeCall, RuntimeEvent, RuntimeHoldReason,
    RuntimeOrigin, Scheduler, StaticEnergyAsset, System, TechnicalCommittee, Treasury,
    TreasuryExtension, CENTS, DAYS, HOURS, MICRO_VTRS, MILLICENTS, MILLI_VTRS, MINUTES, MONTHS,
    NANO_VTRS, PICO_VTRS, UNITS, VNRG,
};

use frame_support::traits::fungible::HoldConsideration;
use frame_support::traits::tokens::{
    pay::{PayAssetFromAccount, PayFromAccount},
    UnityAssetBalanceConversion, UnityOrOuterConversion,
};
use frame_support::traits::{
    BalanceStatus, Currency, EitherOf, Equals, ExistenceRequirement, LinearStoragePrice,
    LockIdentifier, LockableCurrency, OnUnbalanced, ReservableCurrency, SignedImbalance,
    WithdrawReasons,
};
use frame_support::{parameter_types, traits::EitherOfDiverse, weights::Weight, PalletId};
use frame_system::{EnsureRoot, EnsureWithSuccess};
use pallet_treasury::NegativeImbalanceOf;
use polkadot_runtime_common::prod_or_fast;
use sp_core::ConstU32;
use sp_runtime::traits::{AccountIdConversion, IdentityLookup};
use sp_runtime::{DispatchError, DispatchResult, Perbill, Permill};
use static_assertions::const_assert;

pub const fn deposit(items: u32, bytes: u32) -> Balance {
    items as Balance * 20 * CENTS + (bytes as Balance) * MILLICENTS
}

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
    pub const PreimageMaxSize: u32 = 4096 * 1024;
    pub const PreimageBaseDeposit: Balance = deposit(2, 64);
    pub const PreimageByteDeposit: Balance = deposit(0, 1);
    pub const PreimageHoldReason: RuntimeHoldReason = RuntimeHoldReason::Preimage(pallet_preimage::HoldReason::Preimage);
}

impl pallet_preimage::Config for Runtime {
    type WeightInfo = pallet_preimage::weights::SubstrateWeight<Runtime>;
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type ManagerOrigin = EnsureRoot<AccountId>;
    type Consideration = HoldConsideration<
        AccountId,
        Balances,
        PreimageHoldReason,
        LinearStoragePrice<PreimageBaseDeposit, PreimageByteDeposit, Balance>,
    >;
}

parameter_types! {
    pub CouncilMotionDuration: BlockNumber = prod_or_fast!(7 * DAYS, 5 * MINUTES, "VITREUS_MOTION_DURATION");
    pub const CouncilMaxProposals: u32 = 100;
    pub const CouncilMaxMembers: u32 = 100;
    pub MaxProposalWeight: Weight = Perbill::from_percent(50) * BlockWeights::get().max_block;
}

pub type CouncilCollective = pallet_collective::Instance1;
impl pallet_collective::Config<CouncilCollective> for Runtime {
    type RuntimeOrigin = RuntimeOrigin;
    type Proposal = RuntimeCall;
    type RuntimeEvent = RuntimeEvent;
    type MotionDuration = CouncilMotionDuration;
    type MaxProposals = CouncilMaxProposals;
    type MaxMembers = CouncilMaxMembers;
    type DefaultVote = pallet_collective::PrimeDefaultVote;
    type WeightInfo = pallet_collective::weights::SubstrateWeight<Runtime>;
    type SetMembersOrigin = EnsureRoot<AccountId>;
    type DisapproveOrigin = EnsureRoot<AccountId>;
    type KillOrigin = EnsureRoot<AccountId>;
    type Consideration = ();
    type MaxProposalWeight = MaxProposalWeight;
}

parameter_types! {
    // One storage item; key size is 20+32; value is size 4+4+16+20 bytes = 44 bytes.
    pub const DepositBase: Balance = deposit(1, 96);
    // Additional storage item size of 20 bytes.
    pub const DepositFactor: Balance = deposit(0, 20);
    pub const MaxSignatories: u32 = 100;
}

impl pallet_multisig::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type Currency = Balances;
    type DepositBase = DepositBase;
    type DepositFactor = DepositFactor;
    type MaxSignatories = MaxSignatories;
    type WeightInfo = pallet_multisig::weights::SubstrateWeight<Runtime>;
    type BlockNumberProvider = System;
}

parameter_types! {
    pub const CandidacyBond: Balance = 1 * UNITS;
    // 1 storage item created, key size is 20 bytes, value size is 16+16.
    pub const VotingBondBase: Balance = deposit(1, 52);
    // additional data per vote is 20 bytes (account id).
    pub const VotingBondFactor: Balance = deposit(0, 20);
    pub const DesiredMembers: u32 = 7;
    pub const DesiredRunnersUp: u32 = 7;
    // TODO: remove `storage` after April of 2025
    pub storage TermDuration: BlockNumber = prod_or_fast!(6 * MONTHS, 10 * MINUTES);
    pub const MaxCandidates: u32 = 64;
    pub const MaxVoters: u32 = 512;
    pub const MaxVotesPerVoter: u32 = 16;
    pub const ElectionsPhragmenPalletId: LockIdentifier = *b"electphr";
}

// Make sure that there are no more than `MaxMembers` members elected via elections-phragmen.
const_assert!(DesiredMembers::get() <= CouncilMaxMembers::get());

impl pallet_elections_phragmen::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type PalletId = ElectionsPhragmenPalletId;
    type Currency = VotingCurrency;
    type ChangeMembers = Council;
    type InitializeMembers = ();
    type CurrencyToVote = sp_staking::currency_to_vote::U128CurrencyToVote;
    type CandidacyBond = CandidacyBond;
    type VotingBondBase = VotingBondBase;
    type VotingBondFactor = VotingBondFactor;
    type LoserCandidate = Treasury;
    type KickedMember = Treasury;
    type DesiredMembers = DesiredMembers;
    type DesiredRunnersUp = DesiredRunnersUp;
    type TermDuration = TermDuration;
    type MaxCandidates = MaxCandidates;
    type MaxVoters = MaxVoters;
    type MaxVotesPerVoter = MaxVotesPerVoter;
    type WeightInfo = pallet_elections_phragmen::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub TechnicalMotionDuration: BlockNumber = prod_or_fast!(7 * DAYS, 5 * MINUTES, "VITREUS_MOTION_DURATION");
    pub const TechnicalMaxProposals: u32 = 100;
    pub const TechnicalMaxMembers: u32 = 100;
}

pub type TechnicalCollective = pallet_collective::Instance2;
impl pallet_collective::Config<TechnicalCollective> for Runtime {
    type RuntimeOrigin = RuntimeOrigin;
    type Proposal = RuntimeCall;
    type RuntimeEvent = RuntimeEvent;
    type MotionDuration = TechnicalMotionDuration;
    type MaxProposals = TechnicalMaxProposals;
    type MaxProposalWeight = MaxProposalWeight;
    type MaxMembers = TechnicalMaxMembers;
    type DefaultVote = pallet_collective::PrimeDefaultVote;
    type SetMembersOrigin = EnsureRoot<AccountId>;
    type DisapproveOrigin = EnsureRoot<AccountId>;
    type KillOrigin = EnsureRoot<AccountId>;
    type Consideration = ();
    type WeightInfo = pallet_collective::weights::SubstrateWeight<Runtime>;
}

impl pallet_membership::Config<pallet_membership::Instance1> for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type AddOrigin = MoreThanHalfCouncil;
    type RemoveOrigin = MoreThanHalfCouncil;
    type SwapOrigin = MoreThanHalfCouncil;
    type ResetOrigin = MoreThanHalfCouncil;
    type PrimeOrigin = MoreThanHalfCouncil;
    type MembershipInitialized = TechnicalCommittee;
    type MembershipChanged = TechnicalCommittee;
    type MaxMembers = TechnicalMaxMembers;
    type WeightInfo = pallet_membership::weights::SubstrateWeight<Runtime>;
}

parameter_types! {
    pub const ProposalBond: Permill = Permill::from_percent(5);
    pub const ProposalBondMinimum: Balance = 10 * MILLI_VTRS;
    pub const ProposalBondMaximum: Balance = 10 * UNITS;
    pub SpendPeriod: BlockNumber = prod_or_fast!(24 * DAYS, 1 * DAYS, "VITREUS_SPEND_PERIOD");
    pub const Burn: Permill = Permill::from_percent(0);
    pub const TreasuryPalletId: PalletId = PalletId(*b"py/trsry");
    pub const PayoutSpendPeriod: BlockNumber = 30 * DAYS;
    pub const DataDepositPerByte: Balance = 100 * PICO_VTRS;
    pub const MaxApprovals: u32 = 100;
    pub const MaxAuthorities: u32 = 100_000;
    pub const MaxKeys: u32 = 10_000;
    pub const MaxPeerInHeartbeats: u32 = 10_000;
    pub const MaxPeerDataEncodingSize: u32 = 1_000;
    pub const RootSpendOriginMaxAmount: Balance = Balance::MAX;
    pub const CouncilSpendOriginMaxAmount: Balance = 500_000 * UNITS;
}

impl pallet_treasury::Config for Runtime {
    type PalletId = TreasuryPalletId;
    type Currency = Balances;
    type RejectOrigin = MoreThanHalfCouncil;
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
    pub const LiquidityPalletId: PalletId = PalletId(*b"liquidty");
    pub const LiquidityReservesPalletId: PalletId = PalletId(*b"liqresrv");
}

pub struct StakingRewardsSink;

impl OnUnbalanced<NegativeImbalanceOf<Runtime>> for StakingRewardsSink {
    fn on_nonzero_unbalanced(amount: NegativeImbalanceOf<Runtime>) {
        let staking_rewards_address: AccountId =
            StakingRewardsPalletId::get().into_account_truncating();
        Balances::resolve_creating(&staking_rewards_address, amount);
    }
}

parameter_types! {
    pub storage TreasuryTargetBalance: Balance = 100_000_000 * UNITS;
    pub storage FeeRecyclingBaseRate: Permill = Permill::from_percent(12);
    pub storage FeeRecyclingScalingFactor: Permill = Permill::from_percent(2);
}

impl pallet_treasury_extension::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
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

parameter_types! {
    pub LaunchPeriod: BlockNumber = prod_or_fast!(3 * DAYS, 3 * HOURS, "VITREUS_LAUNCH_PERIOD");
    pub VotingPeriod: BlockNumber = prod_or_fast!(3 * DAYS, 3 * HOURS, "VITREUS_VOTING_PERIOD");
    pub FastTrackVotingPeriod: BlockNumber = prod_or_fast!(3 * HOURS, 3 * MINUTES, "VITREUS_FAST_TRACK_VOTING_PERIOD");
    pub const MinimumDeposit: Balance = UNITS;
    pub EnactmentPeriod: BlockNumber = prod_or_fast!(3 * DAYS, 3 * HOURS, "VITREUS_ENACTMENT_PERIOD");
    pub CooloffPeriod: BlockNumber = prod_or_fast!(7 * DAYS, 7 * HOURS, "VITREUS_COOLOFF_PERIOD");
    pub const InstantAllowed: bool = true;
    pub const MaxVotes: u32 = 100;
    pub const MaxProposals: u32 = 100;
}

impl pallet_democracy::Config for Runtime {
    type WeightInfo = pallet_democracy::weights::SubstrateWeight<Runtime>;
    type RuntimeEvent = RuntimeEvent;
    type Scheduler = Scheduler;
    type Preimages = Preimage;
    type Currency = DemocracyExtension;
    type EnactmentPeriod = EnactmentPeriod;
    type LaunchPeriod = LaunchPeriod;
    type VotingPeriod = VotingPeriod;
    type VoteLockingPeriod = EnactmentPeriod;
    type MinimumDeposit = MinimumDeposit;
    type InstantAllowed = InstantAllowed;
    type FastTrackVotingPeriod = FastTrackVotingPeriod;
    type CooloffPeriod = CooloffPeriod;
    type MaxVotes = MaxVotes;
    type MaxProposals = MaxProposals;
    type MaxDeposits = ConstU32<100>;
    type MaxBlacklisted = ConstU32<100>;
    /// A straight majority of the council can decide what their next motion is.
    type ExternalOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 1, 2>,
        frame_system::EnsureRoot<AccountId>,
    >;
    /// A 60% super-majority can have the next scheduled referendum be a straight majority-carries vote.
    type ExternalMajorityOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 3, 5>,
        frame_system::EnsureRoot<AccountId>,
    >;
    /// A unanimous council can have the next scheduled referendum be a straight default-carries
    /// (NTB) vote.
    type ExternalDefaultOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 1, 1>,
        frame_system::EnsureRoot<AccountId>,
    >;
    #[cfg(feature = "mainnet-runtime")]
    type SubmitOrigin = frame_system::EnsureSigned<AccountId>;
    // Only Root submits public proposals on testnet, with the deposit reserved from the treasury.
    #[cfg(feature = "testnet-runtime")]
    type SubmitOrigin = frame_system::EnsureRootWithSuccess<AccountId, TreasuryAccountId<Runtime>>;
    /// Two thirds of the technical committee can have an `ExternalMajority/ExternalDefault` vote
    /// be tabled immediately and with a shorter voting/enactment period.
    type FastTrackOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, 2, 3>,
        frame_system::EnsureRoot<AccountId>,
    >;
    type InstantOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, 1, 1>,
        frame_system::EnsureRoot<AccountId>,
    >;
    // To cancel a proposal which has been passed, 2/3 of the council must agree to it.
    type CancellationOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 2, 3>,
        EnsureRoot<AccountId>,
    >;
    type BlacklistOrigin = EnsureRoot<AccountId>;
    // To cancel a proposal before it has been passed, the technical committee must be unanimous or
    // Root must agree.
    type CancelProposalOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, 1, 1>,
        EnsureRoot<AccountId>,
    >;
    // Any single technical committee member may veto a coming council proposal, however they can
    // only do it once and it lasts only for the cooloff period.
    type VetoOrigin = pallet_collective::EnsureMember<AccountId, TechnicalCollective>;
    type PalletsOrigin = OriginCaller;
    type Slash = Treasury;
}

impl pallet_democracy_extension::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type ManageOrigin = EitherOfDiverse<
        pallet_collective::EnsureProportionAtLeast<AccountId, TechnicalCollective, 2, 3>,
        frame_system::EnsureRoot<AccountId>,
    >;
    type Currency = VotingCurrency;
}

/// [`Balances`] that reports the total balance as the free balance.
///
/// Democracy and elections cap a vote at the voter's free balance. Through this wrapper they cap it
/// at the total balance, so VTRS that the voter has staked or reserved count too. Everything else
/// goes to [`Balances`] unchanged.
///
/// Democracy reads the free balance in `try_vote` and `try_delegate`, to cap votes. Elections reads
/// it in `vote`, to cap votes, and in its genesis build, to check the stake of members.
///
/// # Warning
///
/// When either pallet is upgraded, check how its new version uses the currency traits. A new read
/// of the free balance would see the total balance too.
pub struct VotingCurrency;

impl Currency<AccountId> for VotingCurrency {
    type Balance = Balance;
    type PositiveImbalance = <Balances as Currency<AccountId>>::PositiveImbalance;
    type NegativeImbalance = <Balances as Currency<AccountId>>::NegativeImbalance;

    fn total_balance(who: &AccountId) -> Balance {
        Balances::total_balance(who)
    }

    fn can_slash(who: &AccountId, value: Balance) -> bool {
        Balances::can_slash(who, value)
    }

    fn total_issuance() -> Balance {
        Balances::total_issuance()
    }

    fn active_issuance() -> Balance {
        Balances::active_issuance()
    }

    fn deactivate(amount: Balance) {
        Balances::deactivate(amount)
    }

    fn reactivate(amount: Balance) {
        Balances::reactivate(amount)
    }

    fn minimum_balance() -> Balance {
        Balances::minimum_balance()
    }

    fn burn(amount: Balance) -> Self::PositiveImbalance {
        <Balances as Currency<AccountId>>::burn(amount)
    }

    fn issue(amount: Balance) -> Self::NegativeImbalance {
        Balances::issue(amount)
    }

    fn pair(amount: Balance) -> (Self::PositiveImbalance, Self::NegativeImbalance) {
        Balances::pair(amount)
    }

    fn free_balance(who: &AccountId) -> Balance {
        Balances::total_balance(who)
    }

    fn ensure_can_withdraw(
        who: &AccountId,
        amount: Balance,
        reasons: WithdrawReasons,
        new_balance: Balance,
    ) -> DispatchResult {
        Balances::ensure_can_withdraw(who, amount, reasons, new_balance)
    }

    fn transfer(
        source: &AccountId,
        dest: &AccountId,
        value: Balance,
        existence_requirement: ExistenceRequirement,
    ) -> DispatchResult {
        <Balances as Currency<AccountId>>::transfer(source, dest, value, existence_requirement)
    }

    fn slash(who: &AccountId, value: Balance) -> (Self::NegativeImbalance, Balance) {
        Balances::slash(who, value)
    }

    fn deposit_into_existing(
        who: &AccountId,
        value: Balance,
    ) -> Result<Self::PositiveImbalance, DispatchError> {
        Balances::deposit_into_existing(who, value)
    }

    fn resolve_into_existing(
        who: &AccountId,
        value: Self::NegativeImbalance,
    ) -> Result<(), Self::NegativeImbalance> {
        Balances::resolve_into_existing(who, value)
    }

    fn deposit_creating(who: &AccountId, value: Balance) -> Self::PositiveImbalance {
        Balances::deposit_creating(who, value)
    }

    fn resolve_creating(who: &AccountId, value: Self::NegativeImbalance) {
        Balances::resolve_creating(who, value)
    }

    fn withdraw(
        who: &AccountId,
        value: Balance,
        reasons: WithdrawReasons,
        liveness: ExistenceRequirement,
    ) -> Result<Self::NegativeImbalance, DispatchError> {
        Balances::withdraw(who, value, reasons, liveness)
    }

    fn settle(
        who: &AccountId,
        value: Self::PositiveImbalance,
        reasons: WithdrawReasons,
        liveness: ExistenceRequirement,
    ) -> Result<(), Self::PositiveImbalance> {
        Balances::settle(who, value, reasons, liveness)
    }

    fn make_free_balance_be(
        who: &AccountId,
        balance: Balance,
    ) -> SignedImbalance<Balance, Self::PositiveImbalance> {
        Balances::make_free_balance_be(who, balance)
    }
}

impl ReservableCurrency<AccountId> for VotingCurrency {
    fn can_reserve(who: &AccountId, value: Balance) -> bool {
        Balances::can_reserve(who, value)
    }

    fn slash_reserved(who: &AccountId, value: Balance) -> (Self::NegativeImbalance, Balance) {
        Balances::slash_reserved(who, value)
    }

    fn reserved_balance(who: &AccountId) -> Balance {
        Balances::reserved_balance(who)
    }

    fn reserve(who: &AccountId, value: Balance) -> DispatchResult {
        Balances::reserve(who, value)
    }

    fn unreserve(who: &AccountId, value: Balance) -> Balance {
        Balances::unreserve(who, value)
    }

    fn repatriate_reserved(
        slashed: &AccountId,
        beneficiary: &AccountId,
        value: Balance,
        status: BalanceStatus,
    ) -> Result<Balance, DispatchError> {
        Balances::repatriate_reserved(slashed, beneficiary, value, status)
    }
}

impl LockableCurrency<AccountId> for VotingCurrency {
    type Moment = <Balances as LockableCurrency<AccountId>>::Moment;
    type MaxLocks = <Balances as LockableCurrency<AccountId>>::MaxLocks;

    fn set_lock(id: LockIdentifier, who: &AccountId, amount: Balance, reasons: WithdrawReasons) {
        Balances::set_lock(id, who, amount, reasons)
    }

    fn extend_lock(id: LockIdentifier, who: &AccountId, amount: Balance, reasons: WithdrawReasons) {
        Balances::extend_lock(id, who, amount, reasons)
    }

    fn remove_lock(id: LockIdentifier, who: &AccountId) {
        Balances::remove_lock(id, who)
    }
}
