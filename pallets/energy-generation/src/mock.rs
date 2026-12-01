//! Test utilities

#![allow(unused_imports)]

use crate::{self as pallet_energy_generation, *};
use frame_support::weights::Weight;
use frame_support::{
    assert_ok, derive_impl, ord_parameter_types, parameter_types,
    storage::{types::ValueQuery, StorageValue},
    traits::{
        AsEnsureOriginWithArg, ConstU128, ConstU32, ConstU64, Currency, EitherOfDiverse,
        FindAuthor, Get, Hooks, Imbalance, OnUnbalanced, OneSessionHandler,
    },
    weights::constants::RocksDbWeight,
    Twox64Concat,
};
use frame_system::{EnsureRoot, EnsureSigned, EnsureSignedBy};
use pallet_reputation::{
    ReputationPoint, ReputationRecord, ReputationTier, RANKS_PER_TIER, REPUTATION_POINTS_PER_BLOCK,
};
use parity_scale_codec::Compact;
use sp_core::H256;
use sp_runtime::{
    curve::PiecewiseLinear,
    testing::{Header, TestSignature, UintAuthorityId},
    traits::{Dispatchable, IdentifyAccount, IdentityLookup, Verify, Zero},
    BuildStorage, FixedPointNumber, FixedU64, MultiSignature, Percent,
};
use sp_staking::offence::{OffenceDetails, OnOffenceHandler};
use sp_std::vec;
use vitreus_runtime_common::{EraSessionLookup, ExposureMultiplier, OnSessionChange};

pub const INIT_TIMESTAMP: u64 = 30_000;
pub const BLOCK_TIME: u64 = 1000;

/// The AccountId alias in this test module.
pub(crate) type AccountId = u64;
pub(crate) type Nonce = u64;
pub(crate) type BlockNumber = u64;
pub(crate) type Balance = u128;

/// Another session handler struct to test on_disabled.
pub struct OtherSessionHandler;
impl OneSessionHandler<AccountId> for OtherSessionHandler {
    type Key = UintAuthorityId;

    fn on_genesis_session<'a, I>(_: I)
    where
        I: 'a + Iterator<Item = (&'a AccountId, Self::Key)>,
        AccountId: 'a,
    {
    }

    fn on_new_session<'a, I>(_: bool, _: I, _: I)
    where
        I: 'a + Iterator<Item = (&'a AccountId, Self::Key)>,
        AccountId: 'a,
    {
    }

    fn on_disabled(_validator_index: u32) {}
}

impl sp_runtime::BoundToRuntimeAppPublic for OtherSessionHandler {
    type Public = UintAuthorityId;
}

pub fn is_disabled(controller: AccountId) -> bool {
    let stash = PowerPlant::ledger(controller).unwrap().stash;
    let validator_index = match Session::validators().iter().position(|v| *v == stash) {
        Some(index) => index as u32,
        None => return false,
    };

    Session::disabled_validators().contains(&validator_index)
}

type Block = frame_system::mocking::MockBlock<Test>;

frame_support::construct_runtime!(
    pub enum Test {
        System: frame_system,
        Authorship: pallet_authorship,
        Timestamp: pallet_timestamp,
        Balances: pallet_balances,
        Assets: pallet_assets,
        ReputationPallet: pallet_reputation,
        PowerPlant: pallet_energy_generation,
        Session: pallet_session,
        Historical: pallet_session::historical,
    }
);

/// Author of block is always 11
pub struct Author11;
impl FindAuthor<AccountId> for Author11 {
    fn find_author<'a, I>(_digests: I) -> Option<AccountId>
    where
        I: 'a + IntoIterator<Item = (frame_support::ConsensusEngineId, &'a [u8])>,
    {
        Some(11)
    }
}

parameter_types! {
    pub static SessionsPerEra: SessionIndex = 3;
    pub static ExistentialDeposit: Balance = 1;
    pub static SlashDeferDuration: EraIndex = 0;
    pub static Period: BlockNumber = 5;
    pub static Offset: BlockNumber = 0;
}

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type DbWeight = RocksDbWeight;
    type Nonce = Nonce;
    type Block = Block;
    type AccountId = AccountId;
    type Lookup = IdentityLookup<Self::AccountId>;
    type BlockHashCount = frame_support::traits::ConstU64<250>;
    type AccountData = pallet_balances::AccountData<Balance>;
    type OnNewAccount = ReputationPallet;
    type OnKilledAccount = ReputationPallet;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type MaxLocks = frame_support::traits::ConstU32<1024>;
    type MaxReserves = ();
    type ReserveIdentifier = [u8; 8];
    type Balance = Balance;
    type ExistentialDeposit = ExistentialDeposit;
    type AccountStore = System;
    type FreezeIdentifier = ();
    type MaxFreezes = ();
    type RuntimeHoldReason = RuntimeHoldReason;
}

impl pallet_reputation::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type WeightInfo = ();
}

parameter_types! {
    pub const AssetDeposit: Balance = 0;
    pub const AssetAccountDeposit: Balance = 0;
    pub const ApprovalDeposit: Balance = 0;
    pub const AssetsStringLimit: u32 = 50;
    pub const MetadataDepositBase: Balance = 0;
    pub const MetadataDepositPerByte: Balance = 0;
}

pub type AssetId = u32;

#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config for Test {
    type Balance = Balance;
    type AssetId = AssetId;
    type Currency = Balances;
    type ForceOrigin = EnsureRoot<AccountId>;
    type AssetDeposit = AssetDeposit;
    type AssetAccountDeposit = AssetAccountDeposit;
    type MetadataDepositBase = MetadataDepositBase;
    type MetadataDepositPerByte = MetadataDepositPerByte;
    type ApprovalDeposit = ApprovalDeposit;
    type StringLimit = AssetsStringLimit;
    type Freezer = ();
    type RemoveItemsLimit = ConstU32<1000>;
    type AssetIdParameter = Compact<AssetId>;
    type CreateOrigin = AsEnsureOriginWithArg<EnsureSigned<AccountId>>;
}

sp_runtime::impl_opaque_keys! {
    pub struct SessionKeys {
        pub other: OtherSessionHandler,
    }
}

impl pallet_session::Config for Test {
    type SessionManager = pallet_session::historical::NoteHistoricalRoot<Test, PowerPlant>;
    type Keys = SessionKeys;
    type ShouldEndSession = pallet_session::PeriodicSessions<Period, Offset>;
    type SessionHandler = (OtherSessionHandler,);
    type RuntimeEvent = RuntimeEvent;
    type ValidatorId = AccountId;
    type ValidatorIdOf = crate::StashOf<Test>;
    type NextSessionRotation = pallet_session::PeriodicSessions<Period, Offset>;
    type WeightInfo = ();
    type DisablingStrategy = pallet_session::disabling::UpToLimitDisablingStrategy;
    type Currency = Balances;
    type KeyDeposit = ();
}

impl pallet_session::historical::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type FullIdentification = crate::Exposure<AccountId, Balance>;
    type FullIdentificationOf = crate::ExposureOf<Test>;
}

impl pallet_authorship::Config for Test {
    type FindAuthor = Author11;
    type EventHandler = Pallet<Test>;
}

#[derive_impl(pallet_timestamp::config_preludes::TestDefaultConfig)]
impl pallet_timestamp::Config for Test {
    type MinimumPeriod = ConstU64<5>;
}

pallet_staking_reward_curve::build! {
    const I_NPOS: PiecewiseLinear<'static> = curve!(
        min_inflation: 0_025_000,
        max_inflation: 0_100_000,
        ideal_stake: 0_500_000,
        falloff: 0_050_000,
        max_piece_count: 40,
        test_precision: 0_005_000,
    );
}

parameter_types! {
    pub const BondingDuration: EraIndex = 3;
    pub const RewardCurve: &'static PiecewiseLinear<'static> = &I_NPOS;
    pub const OffendingValidatorsThreshold: Perbill = Perbill::from_percent(75);
}

parameter_types! {
    pub static RewardRemainderUnbalanced: u128 = 0;
    pub static SlashUnbalanced: u128 = 0;
}

pub struct RewardRemainderMock;

impl OnUnbalanced<StakeNegativeImbalanceOf<Test>> for RewardRemainderMock {
    fn on_nonzero_unbalanced(amount: StakeNegativeImbalanceOf<Test>) {
        RewardRemainderUnbalanced::mutate(|v| {
            *v += amount.peek();
        });
        drop(amount);
    }
}

pub struct SlashMock;

impl OnUnbalanced<StakeNegativeImbalanceOf<Test>> for SlashMock {
    fn on_nonzero_unbalanced(amount: StakeNegativeImbalanceOf<Test>) {
        SlashUnbalanced::mutate(|v| {
            *v += amount.peek();
        });
        drop(amount);
    }
}

parameter_types! {
    pub const VNRG: AssetId = 1;
    pub static BatterySlotCapacity: EnergyOf<Test> = EnergyOf::<Test>::from(100_000_000_000u128);
    pub static MaxCooperations: u32 = 16;
    pub static HistoryDepth: u32 = 80;
    pub static MaxUnlockingChunks: u32 = 32;
    pub static RewardOnUnbalanceWasCalled: bool = false;
    pub static LedgerSlashPerEra: (StakeOf<Test>, BTreeMap<EraIndex, StakeOf<Test>>) = (Zero::zero(), BTreeMap::new());
    pub static MaxWinners: u32 = 100;
    pub static ValidatorReputationTier: ReputationTier = ReputationTier::Vanguard(1);
    pub static CollaborativeValidatorReputationTier: ReputationTier = ReputationTier::Trailblazer(1);
}

pub struct MockReward;
impl OnUnbalanced<EnergyDebtOf<Test>> for MockReward {
    fn on_unbalanced(_: EnergyDebtOf<Test>) {
        RewardOnUnbalanceWasCalled::set(true);
    }
}

pub struct EventListenerMock;
impl OnStakingUpdate<AccountId, Balance> for EventListenerMock {
    fn on_slash(
        _pool_account: &AccountId,
        slashed_bonded: Balance,
        slashed_chunks: &BTreeMap<EraIndex, Balance>,
        _slashed_total: Balance,
    ) {
        LedgerSlashPerEra::set((slashed_bonded, slashed_chunks.clone()));
    }
}

#[frame_support::storage_alias]
pub(crate) type ValidatorExposureMultiplier<T: Config> =
    StorageMap<Pallet<T>, Twox64Concat, u64, FixedU64, ValueQuery>;

pub struct MockValidatorExposureMultiplier;
impl ExposureMultiplier<u64> for MockValidatorExposureMultiplier {
    fn bonus_part(account_id: &u64) -> FixedU64 {
        ValidatorExposureMultiplier::<Test>::get(account_id)
    }
}

#[frame_support::storage_alias]
pub(crate) type CooperatorExposureMultiplier<T: Config> =
    StorageMap<Pallet<T>, Twox64Concat, u64, FixedU64, ValueQuery>;

pub struct MockCooperatorExposureMultiplier;
impl ExposureMultiplier<u64> for MockCooperatorExposureMultiplier {
    fn bonus_part(account_id: &u64) -> FixedU64 {
        CooperatorExposureMultiplier::<Test>::get(account_id)
    }
}

pub(crate) const DISABLING_LIMIT_FACTOR: usize = 3;

// The session listener and the era energy calculator log their calls here, in call order, so
// tests can check the order.
parameter_types! {
    pub static EraCalls: Vec<EraCall> = Vec::new();
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EraCall {
    /// `session` started while the active era was `active_era`, whose first session is
    /// `era_start`.
    NewSession {
        session: SessionIndex,
        active_era: Option<EraIndex>,
        era_start: Option<SessionIndex>,
    },
    /// The energy generated in `era` was calculated.
    Calculate { era: EraIndex },
}

/// Reads the active era through [`EraSessionLookup`], as dynamic-energy does to find the first
/// session of an era.
pub struct MockSessionChangeListener;
impl OnSessionChange for MockSessionChangeListener {
    fn on_new_session(session: SessionIndex) {
        let active_era = <PowerPlant as EraSessionLookup>::active_era();
        let era_start = active_era
            .and_then(<PowerPlant as EraSessionLookup>::session_range_for_era)
            .map(|(start, _)| start);

        EraCalls::mutate(|calls| {
            calls.push(EraCall::NewSession { session, active_era, era_start })
        });
    }
}

pub struct MockEraEnergyRateCalculator;
impl vitreus_runtime_common::EraEnergyRateCalculator<u128> for MockEraEnergyRateCalculator {
    fn calculate(era: EraIndex) -> Option<u128> {
        EraCalls::mutate(|calls| calls.push(EraCall::Calculate { era }));
        Some(2000000)
    }
}

impl pallet_energy_generation::Config for Test {
    type AdminOrigin = EnsureOneOrRoot;
    type BatterySlotCapacity = BatterySlotCapacity;
    type BenchmarkingConfig = TestBenchmarkingConfig;
    type BondingDuration = BondingDuration;
    type CollaborativeValidatorReputationTier = CollaborativeValidatorReputationTier;
    type EnergyAssetId = VNRG;
    type EraEnergyRateCalculator = MockEraEnergyRateCalculator;
    type HistoryDepth = HistoryDepth;
    type MaxCooperations = MaxCooperations;
    type MaxCooperatorRewardedPerValidator = ConstU32<64>;
    type MaxUnlockingChunks = MaxUnlockingChunks;
    type NextNewSession = Session;
    type EventListeners = EventListenerMock;
    type SessionChangeListeners = MockSessionChangeListener;
    type DisablingStrategy =
        pallet_energy_generation::UpToLimitDisablingStrategy<DISABLING_LIMIT_FACTOR>;
    type ValidatorExposureMultiplier = MockValidatorExposureMultiplier;
    type CooperatorExposureMultiplier = MockCooperatorExposureMultiplier;
    type Reward = MockReward;
    type RewardRemainder = RewardRemainderMock;
    type RuntimeEvent = RuntimeEvent;
    type RuntimeHoldReason = RuntimeHoldReason;
    type SessionInterface = Self;
    type SessionsPerEra = SessionsPerEra;
    type Slash = SlashMock;
    type SlashDeferDuration = SlashDeferDuration;
    type StakeBalance = <Self as pallet_balances::Config>::Balance;
    type StakeCurrency = Balances;
    type ThisWeightInfo = ();
    type UnixTime = Timestamp;
    type ValidatorReputationTier = ValidatorReputationTier;
    type ValidatorNacLevel = ();
    type OnVipMembershipHandler = TestVipMembershipHandler;
}

// Implement the trait for a specific type
pub struct TestVipMembershipHandler;

impl OnVipMembershipHandler<u64, Weight, Perbill> for TestVipMembershipHandler {
    fn change_quarter_info() -> Weight {
        Weight::zero()
    }

    fn kick_account_from_vip(_account: &u64) -> Weight {
        Weight::zero()
    }

    fn update_active_stake(_account: &u64) -> Weight {
        Weight::zero()
    }

    fn get_tax_percent(_account: &u64) -> Perbill {
        Perbill::default()
    }
}

pub(crate) type StakingCall = crate::Call<Test>;
pub(crate) type TestCall = <Test as frame_system::Config>::RuntimeCall;

pub enum CooperateSelector {
    CooperateWithDefault,
    CooperateWith(Vec<(AccountId, Balance)>),
    NoCooperate,
}

pub struct ExtBuilder {
    cooperate: CooperateSelector,
    validator_count: u32,
    minimum_validator_count: u32,
    invulnerables: Vec<AccountId>,
    has_stakers: bool,
    initialize_first_session: bool,
    pub min_cooperator_bond: Balance,
    min_common_validator_bond: Balance,
    min_trust_validator_bond: Balance,
    balance_factor: Balance,
    status: BTreeMap<AccountId, StakerStatus<AccountId, Balance>>,
    stakes: BTreeMap<AccountId, Balance>,
    stakers: Vec<(AccountId, AccountId, Balance, StakerStatus<AccountId, Balance>)>,
    energy_per_stake_currency: Balance,
    block_authoring_reward: ReputationPoint,
}

impl Default for ExtBuilder {
    fn default() -> Self {
        Self {
            cooperate: CooperateSelector::CooperateWithDefault,
            validator_count: 2,
            minimum_validator_count: 0,
            balance_factor: 1,
            invulnerables: vec![],
            has_stakers: true,
            initialize_first_session: true,
            min_cooperator_bond: ExistentialDeposit::get(),
            min_common_validator_bond: ExistentialDeposit::get(),
            min_trust_validator_bond: ExistentialDeposit::get(),
            status: Default::default(),
            stakes: Default::default(),
            stakers: Default::default(),
            energy_per_stake_currency: 5,
            block_authoring_reward: ReputationPoint(12),
        }
    }
}

impl ExtBuilder {
    pub fn existential_deposit(self, existential_deposit: Balance) -> Self {
        EXISTENTIAL_DEPOSIT.with(|v| *v.borrow_mut() = existential_deposit);
        self
    }
    pub fn cooperate(mut self, cooperate: CooperateSelector) -> Self {
        self.cooperate = cooperate;
        self
    }
    pub fn no_cooperate(mut self) -> Self {
        self.cooperate = CooperateSelector::NoCooperate;
        self
    }
    pub fn default_cooperate(mut self) -> Self {
        self.cooperate = CooperateSelector::CooperateWithDefault;
        self
    }
    pub fn validator_count(mut self, count: u32) -> Self {
        self.validator_count = count;
        self
    }
    pub fn minimum_validator_count(mut self, count: u32) -> Self {
        self.minimum_validator_count = count;
        self
    }
    pub fn slash_defer_duration(self, eras: EraIndex) -> Self {
        SLASH_DEFER_DURATION.with(|v| *v.borrow_mut() = eras);
        self
    }
    pub fn invulnerables(mut self, invulnerables: Vec<AccountId>) -> Self {
        self.invulnerables = invulnerables;
        self
    }
    pub fn session_per_era(self, length: SessionIndex) -> Self {
        SESSIONS_PER_ERA.with(|v| *v.borrow_mut() = length);
        self
    }
    pub fn period(self, length: BlockNumber) -> Self {
        PERIOD.with(|v| *v.borrow_mut() = length);
        self
    }
    pub fn has_stakers(mut self, has: bool) -> Self {
        self.has_stakers = has;
        self
    }
    pub fn initialize_first_session(mut self, init: bool) -> Self {
        self.initialize_first_session = init;
        self
    }
    pub fn offset(self, offset: BlockNumber) -> Self {
        OFFSET.with(|v| *v.borrow_mut() = offset);
        self
    }
    pub fn min_cooperator_bond(mut self, amount: Balance) -> Self {
        self.min_cooperator_bond = amount;
        self
    }
    pub fn min_common_validator_bond(mut self, amount: Balance) -> Self {
        self.min_common_validator_bond = amount;
        self
    }
    pub fn min_trust_validator_bond(mut self, amount: Balance) -> Self {
        self.min_trust_validator_bond = amount;
        self
    }
    pub fn set_status(mut self, who: AccountId, status: StakerStatus<AccountId, Balance>) -> Self {
        self.status.insert(who, status);
        self
    }
    pub fn set_stake(mut self, who: AccountId, stake: Balance) -> Self {
        self.stakes.insert(who, stake);
        self
    }
    pub fn add_staker(
        mut self,
        stash: AccountId,
        ctrl: AccountId,
        stake: Balance,
        status: StakerStatus<AccountId, Balance>,
    ) -> Self {
        self.stakers.push((stash, ctrl, stake, status));
        self
    }
    pub fn balance_factor(mut self, factor: Balance) -> Self {
        self.balance_factor = factor;
        self
    }
    fn build(self) -> sp_io::TestExternalities {
        sp_tracing::try_init_simple();
        let mut storage = frame_system::GenesisConfig::<Test>::default().build_storage().unwrap();

        let _ = pallet_assets::GenesisConfig::<Test> {
            assets: vec![(VNRG::get(), 1, true, 1)],
            ..Default::default()
        }
        .assimilate_storage(&mut storage);

        let validator_reputation = ReputationRecord {
            reputation: <Test as pallet::pallet::Config>::ValidatorReputationTier::get().into(),
            updated: 0,
        };
        let collab_validator_rep = ReputationRecord {
            reputation:
                <Test as pallet::pallet::Config>::CollaborativeValidatorReputationTier::get().into(),
            updated: 0,
        };
        let _ = pallet_reputation::GenesisConfig::<Test> {
            accounts: vec![
                // collaborative validators
                (11, collab_validator_rep.clone()),
                (21, collab_validator_rep),
                // simple validators
                (31, validator_reputation.clone()),
                (41, validator_reputation.clone()),
                (51, validator_reputation.clone()),
                (201, validator_reputation.clone()),
                (202, validator_reputation),
            ],
        }
        .assimilate_storage(&mut storage);

        let _ = pallet_balances::GenesisConfig::<Test> {
            balances: vec![
                (1, 10 * self.balance_factor),
                (2, 20 * self.balance_factor),
                (3, 300 * self.balance_factor),
                (4, 400 * self.balance_factor),
                // controllers
                (10, self.balance_factor),
                (20, self.balance_factor),
                (30, self.balance_factor),
                (40, self.balance_factor),
                (50, self.balance_factor),
                // stashes, with the existential deposit on top: it stays free when they bond
                (11, self.balance_factor * 1000 + ExistentialDeposit::get()),
                (21, self.balance_factor * 2000 + ExistentialDeposit::get()),
                (31, self.balance_factor * 2000 + ExistentialDeposit::get()),
                (41, self.balance_factor * 2000 + ExistentialDeposit::get()),
                (51, self.balance_factor * 2000 + ExistentialDeposit::get()),
                (201, self.balance_factor * 2000 + ExistentialDeposit::get()),
                (202, self.balance_factor * 2000 + ExistentialDeposit::get()),
                // optional cooperator
                (100, self.balance_factor * 2000),
                (101, self.balance_factor * 2000 + ExistentialDeposit::get()),
                // aux accounts
                (60, self.balance_factor),
                (61, self.balance_factor * 2000),
                (70, self.balance_factor),
                (71, self.balance_factor * 2000),
                (80, self.balance_factor),
                (81, self.balance_factor * 2000),
                // This allows us to have a total_payout different from 0.
                (999, 1_000_000_000_000),
            ],
            ..Default::default()
        }
        .assimilate_storage(&mut storage);

        let mut stakers = vec![];
        if self.has_stakers {
            stakers = vec![
                // (stash, ctrl, stake, status)
                // these two will be elected in the default test where we elect 2.
                (11, 10, self.balance_factor * 1000, StakerStatus::Validator),
                (21, 20, self.balance_factor * 1000, StakerStatus::Validator),
                // a loser validator
                (31, 30, self.balance_factor * 500, StakerStatus::Validator),
                // an idle validator
                (41, 40, self.balance_factor * 1000, StakerStatus::Idle),
                (51, 50, self.balance_factor * 1000, StakerStatus::Idle),
                (201, 201, self.balance_factor * 1000, StakerStatus::Idle),
                (202, 202, self.balance_factor * 1000, StakerStatus::Idle),
            ];
            // optionally add a cooperator
            match self.cooperate {
                CooperateSelector::CooperateWithDefault => stakers.push((
                    101,
                    100,
                    self.balance_factor * 500,
                    StakerStatus::Cooperator(vec![(11, 200), (21, 300)]),
                )),
                CooperateSelector::CooperateWith(target) => stakers.push((
                    101,
                    100,
                    self.balance_factor * 500,
                    StakerStatus::Cooperator(target),
                )),
                CooperateSelector::NoCooperate => (),
            }
            // replace any of the status if needed.
            self.status.into_iter().for_each(|(stash, status)| {
                let (_, _, _, ref mut prev_status) = stakers
                    .iter_mut()
                    .find(|s| s.0 == stash)
                    .expect("set_status staker should exist; qed");
                *prev_status = status;
            });
            // replaced any of the stakes if needed.
            self.stakes.into_iter().for_each(|(stash, stake)| {
                let (_, _, ref mut prev_stake, _) = stakers
                    .iter_mut()
                    .find(|s| s.0 == stash)
                    .expect("set_stake staker should exits; qed.");
                *prev_stake = stake;
            });
            // extend stakers if needed.
            stakers.extend(self.stakers)
        }

        let _ = pallet_energy_generation::GenesisConfig::<Test> {
            stakers: stakers.clone(),
            validator_count: self.validator_count,
            minimum_validator_count: self.minimum_validator_count,
            invulnerables: self.invulnerables,
            slash_reward_fraction: Perbill::from_percent(10),
            min_cooperator_bond: self.min_cooperator_bond,
            min_common_validator_bond: self.min_common_validator_bond,
            min_trust_validator_bond: self.min_trust_validator_bond,
            energy_per_stake_currency: self.energy_per_stake_currency,
            block_authoring_reward: self.block_authoring_reward,
            ..Default::default()
        }
        .assimilate_storage(&mut storage);

        let _ = pallet_session::GenesisConfig::<Test> {
            keys: if self.has_stakers {
                // set the keys for the first session.
                stakers
                    .into_iter()
                    .map(|(id, ..)| (id, id, SessionKeys { other: id.into() }))
                    .collect()
            } else {
                // set some dummy validators in genesis.
                (0..self.validator_count as u64)
                    .map(|id| (id, id, SessionKeys { other: id.into() }))
                    .collect()
            },
            ..Default::default()
        }
        .assimilate_storage(&mut storage);

        let mut ext = sp_io::TestExternalities::from(storage);

        if self.initialize_first_session {
            // We consider all test to start after timestamp is initialized This must be ensured by
            // having `timestamp::on_initialize` called before `staking::on_initialize`. Also, if
            // session length is 1, then it is already triggered.
            ext.execute_with(|| {
                System::set_block_number(1);
                Session::on_initialize(1);
                <PowerPlant as Hooks<u64>>::on_initialize(1);
                Timestamp::set_timestamp(INIT_TIMESTAMP);
            });
        }

        ext
    }
    pub fn build_and_execute(self, test: impl FnOnce()) {
        sp_tracing::try_init_simple();
        let mut ext = self.build();
        ext.execute_with(test);
        ext.execute_with(|| {
            PowerPlant::do_try_state(System::block_number()).unwrap();
        });
    }
}

pub(crate) fn active_era() -> EraIndex {
    PowerPlant::active_era().unwrap().index
}

pub(crate) fn current_era() -> EraIndex {
    PowerPlant::current_era().unwrap()
}

pub(crate) fn bond(stash: AccountId, ctrl: AccountId, val: Balance) {
    // The existential deposit stays free, so the stash gets it on top of `val`.
    let _ = Balances::make_free_balance_be(&stash, val + ExistentialDeposit::get());
    let _ = Balances::make_free_balance_be(&ctrl, val);
    assert_ok!(PowerPlant::bond(
        RuntimeOrigin::signed(stash),
        ctrl,
        val,
        RewardDestination::Controller
    ));
}

pub(crate) fn bond_cooperator(
    stash: AccountId,
    ctrl: AccountId,
    val: Balance,
    target: Vec<(AccountId, Balance)>,
) {
    bond(stash, ctrl, val);
    assert_ok!(PowerPlant::cooperate(RuntimeOrigin::signed(ctrl), target));
}

/// The balance of `who` that is staked or can be staked.
pub(crate) fn stakeable_balance(who: &AccountId) -> Balance {
    asset::free_to_stake::<Test>(who) + asset::staked::<Test>(who)
}

/// Sets the balance that `who` has staked or can stake to `value`, keeping the existential
/// deposit free.
///
/// `value` can't be below the stake, since lowering the hold here would bypass the ledger.
pub(crate) fn set_stakeable_balance(who: &AccountId, value: Balance) {
    let staked = asset::staked::<Test>(who);
    assert!(value >= staked);
    let _ = Balances::make_free_balance_be(who, value - staked + ExistentialDeposit::get());
    assert_eq!(stakeable_balance(who), value);
}

/// Progress to the given block, triggering session and era changes as we progress.
///
/// This will finalize the previous block, initialize up to the given block, essentially simulating
/// a block import/propose process where we first initialize the block, then execute some stuff (not
/// in the function), and then finalize the block.
pub(crate) fn run_to_block(n: BlockNumber) {
    PowerPlant::on_finalize(System::block_number());
    for b in (System::block_number() + 1)..=n {
        System::set_block_number(b);
        Session::on_initialize(b);
        <PowerPlant as Hooks<u64>>::on_initialize(b);
        Timestamp::set_timestamp(System::block_number() * BLOCK_TIME + INIT_TIMESTAMP);
        if b != n {
            PowerPlant::on_finalize(System::block_number());
        }
    }
}

/// Progresses from the current block number (whatever that may be) to the `P * session_index + 1`.
pub(crate) fn start_session(session_index: SessionIndex) {
    let end: u64 = if Offset::get().is_zero() {
        (session_index as u64) * Period::get()
    } else {
        Offset::get() + (session_index.saturating_sub(1) as u64) * Period::get()
    };
    run_to_block(end);
    // session must have progressed properly.
    assert_eq!(
        Session::current_index(),
        session_index,
        "current session index = {}, expected = {}",
        Session::current_index(),
        session_index,
    );
}

/// Go one session forward.
pub(crate) fn advance_session() {
    let current_index = Session::current_index();
    start_session(current_index + 1);
}

/// Progress until the given era.
pub(crate) fn start_active_era(era_index: EraIndex) {
    start_session(era_index * <SessionsPerEra as Get<u32>>::get());
    assert_eq!(active_era(), era_index);
    // One way or another, current_era must have changed before the active era, so they must match
    // at this point.
    assert_eq!(current_era(), active_era());
}

pub(crate) fn total_payout_for_era(era_index: EraIndex) -> Balance {
    let rate = ErasEnergyPerStakeCurrency::<Test>::get(era_index).unwrap_or_default();
    let total_stake = ErasTotalStake::<Test>::get(era_index);

    let payout = rate.saturating_mul_int(total_stake);

    assert!(payout > 0);
    payout
}

pub(crate) fn make_validator(controller: AccountId, stash: AccountId, balance: Balance) {
    assert_ok!(ReputationPallet::force_set_points(
        RuntimeOrigin::root(),
        controller,
        CollaborativeValidatorReputationTier::get().into()
    ));

    assert_ok!(ReputationPallet::force_set_points(
        RuntimeOrigin::root(),
        stash,
        CollaborativeValidatorReputationTier::get().into()
    ));

    bond(stash, controller, balance);

    assert_ok!(PowerPlant::validate(
        RuntimeOrigin::signed(controller),
        ValidatorPrefs::default_collaborative()
    ));

    assert_ok!(Session::set_keys(
        RuntimeOrigin::signed(controller),
        SessionKeys { other: controller.into() },
        vec![]
    ));
}

// reputation reward points each account receive per session
pub(crate) fn reputation_per_sessions(num: u64) -> u64 {
    Period::get() * num * *pallet_reputation::REPUTATION_POINTS_PER_BLOCK
}

pub(crate) fn reputation_per_era() -> u64 {
    reputation_per_sessions(SessionsPerEra::get() as u64)
}

pub(crate) fn reward_all_elected() {
    let rewards = <Test as Config>::SessionInterface::validators()
        .into_iter()
        .map(|v| (v, 1.into()));

    <Pallet<Test>>::reward_by_ids(rewards)
}

pub(crate) fn validator_controllers() -> Vec<AccountId> {
    Session::validators()
        .into_iter()
        .map(|s| PowerPlant::bonded(s).expect("no controller for validator"))
        .collect()
}

pub(crate) fn on_offence_in_era(
    offenders: &[OffenceDetails<
        AccountId,
        pallet_session::historical::IdentificationTuple<Test>,
    >],
    slash_fraction: &[Perbill],
    era: EraIndex,
) {
    let bonded_eras = crate::BondedEras::<Test>::get();
    for &(bonded_era, start_session) in bonded_eras.iter() {
        match bonded_era.cmp(&era) {
            sp_std::cmp::Ordering::Equal => {
                let _ = PowerPlant::on_offence(offenders, slash_fraction, start_session);
                return;
            },
            sp_std::cmp::Ordering::Greater => break,
            sp_std::cmp::Ordering::Less => continue,
        }
    }

    if PowerPlant::active_era().unwrap().index == era {
        let _ = PowerPlant::on_offence(
            offenders,
            slash_fraction,
            PowerPlant::eras_start_session_index(era).unwrap(),
        );
    } else {
        panic!("cannot slash in era {}", era);
    }
}

pub(crate) fn on_offence_now(
    offenders: &[OffenceDetails<
        AccountId,
        pallet_session::historical::IdentificationTuple<Test>,
    >],
    slash_fraction: &[Perbill],
) {
    let now = PowerPlant::active_era().unwrap().index;
    on_offence_in_era(offenders, slash_fraction, now)
}

pub(crate) fn add_slash(who: &AccountId) {
    on_offence_now(
        &[OffenceDetails {
            offender: (*who, PowerPlant::eras_stakers(active_era(), *who)),
            reporters: vec![],
        }],
        &[Perbill::from_percent(10)],
    );
}

/// Make all validator and cooperator request their payment
pub(crate) fn make_all_reward_payment(era: EraIndex) {
    let validators: Vec<_> = ErasStakers::<Test>::iter()
        .filter_map(|(e, validator, _)| if e == era { Some(validator) } else { None })
        .collect();

    // reward validators
    for validator_controller in validators.iter().filter_map(PowerPlant::bonded) {
        let ledger = <Ledger<Test>>::get(validator_controller).unwrap();
        assert_ok!(PowerPlant::payout_stakers(RuntimeOrigin::signed(1337), ledger.stash, era));
    }
}

#[macro_export]
macro_rules! assert_session_era {
    ($session:expr, $era:expr) => {
        assert_eq!(
            Session::current_index(),
            $session,
            "wrong session {} != {}",
            Session::current_index(),
            $session,
        );
        assert_eq!(
            Staking::current_era().unwrap(),
            $era,
            "wrong current era {} != {}",
            Staking::current_era().unwrap(),
            $era,
        );
    };
}

pub(crate) fn staking_events() -> Vec<crate::Event<Test>> {
    System::events()
        .into_iter()
        .map(|r| r.event)
        .filter_map(|e| if let RuntimeEvent::PowerPlant(inner) = e { Some(inner) } else { None })
        .collect()
}

parameter_types! {
    static StakingEventsIndex: usize = 0;
}
ord_parameter_types! {
    pub const One: u64 = 1;
}

type EnsureOneOrRoot = EitherOfDiverse<EnsureRoot<AccountId>, EnsureSignedBy<One, AccountId>>;

pub(crate) fn staking_events_since_last_call() -> Vec<crate::Event<Test>> {
    let all: Vec<_> = System::events()
        .into_iter()
        .filter_map(
            |r| if let RuntimeEvent::PowerPlant(inner) = r.event { Some(inner) } else { None },
        )
        .collect();
    let seen = StakingEventsIndex::get();
    StakingEventsIndex::set(all.len());
    all.into_iter().skip(seen).collect()
}

pub(crate) fn controller_stash_reputation_tier(controller: &AccountId) -> Option<ReputationTier> {
    let stash = pallet_energy_generation::Ledger::<Test>::get(controller)
        .expect("Expected to get a controller's ledger")
        .stash;

    account_reputation_tier(&stash)
}

pub(crate) fn account_reputation_tier(account: &AccountId) -> Option<ReputationTier> {
    pallet_reputation::AccountReputation::<Test>::get(account)
        .expect("Expected to get account's reputation record")
        .reputation
        .tier()
}

pub(crate) fn calculate_reward(
    total_payout: Balance,
    total_stake: Balance,
    personal_stake: Balance,
) -> Balance {
    let part = Perbill::from_rational(personal_stake, total_stake);
    part * total_payout
}
