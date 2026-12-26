// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Alexander Pastushenka

use crate as pallet_proxy_limits;
use crate::{CallDescription, DescribeCall};
use alloc::vec;
use frame_support::{
    construct_runtime, derive_impl, parameter_types,
    traits::{
        fungible::{HoldConsideration, NativeFromLeft, NativeOrWithId, UnionOf},
        AsEnsureOriginWithArg, ConstU32, ConstU64, Equals, InstanceFilter, LinearStoragePrice,
    },
};
use frame_system::{EnsureRoot, EnsureSigned};
use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;
use sp_runtime::{traits::BlakeTwo256, BuildStorage, RuntimeDebug};

type Block = frame_system::mocking::MockBlock<Test>;
type AccountId = u64;
type Balance = u64;
type AssetKind = NativeOrWithId<u32>;

construct_runtime!(
    pub struct Test {
        System: frame_system,
        Balances: pallet_balances,
        Assets: pallet_assets,
        Proxy: pallet_proxy,
        ProxyLimits: pallet_proxy_limits,
    }
);

#[derive_impl(frame_system::config_preludes::TestDefaultConfig)]
impl frame_system::Config for Test {
    type Block = Block;
    type AccountData = pallet_balances::AccountData<Balance>;
}

#[derive_impl(pallet_balances::config_preludes::TestDefaultConfig)]
impl pallet_balances::Config for Test {
    type AccountStore = System;
}

#[derive_impl(pallet_assets::config_preludes::TestDefaultConfig)]
impl pallet_assets::Config for Test {
    type Currency = Balances;
    type CreateOrigin = AsEnsureOriginWithArg<EnsureSigned<AccountId>>;
    type ForceOrigin = EnsureRoot<AccountId>;
}

#[derive(
    Copy,
    Clone,
    Default,
    Eq,
    PartialEq,
    Ord,
    PartialOrd,
    Encode,
    Decode,
    DecodeWithMemTracking,
    RuntimeDebug,
    MaxEncodedLen,
    TypeInfo,
)]
pub enum ProxyType {
    #[default]
    Any,
    /// Spend-limited: transfers of the native token and of assets.
    Limited,
}

impl InstanceFilter<RuntimeCall> for ProxyType {
    fn filter(&self, c: &RuntimeCall) -> bool {
        match self {
            ProxyType::Any => true,
            ProxyType::Limited => TestCallDescriptions::describe(self, c).is_some(),
        }
    }

    fn is_superset(&self, o: &Self) -> bool {
        self == &ProxyType::Any || self == o
    }
}

impl pallet_proxy::Config for Test {
    type RuntimeEvent = RuntimeEvent;
    type RuntimeCall = RuntimeCall;
    type Currency = Balances;
    type ProxyType = ProxyType;
    type ProxyDepositBase = ConstU64<1>;
    type ProxyDepositFactor = ConstU64<1>;
    type MaxProxies = ConstU32<4>;
    type WeightInfo = ();
    type CallHasher = BlakeTwo256;
    type MaxPending = ConstU32<2>;
    type AnnouncementDepositBase = ConstU64<1>;
    type AnnouncementDepositFactor = ConstU64<1>;
    type BlockNumberProvider = System;
}

pub struct TestCallDescriptions;

impl DescribeCall<ProxyType, RuntimeCall, AccountId, AssetKind> for TestCallDescriptions {
    fn describe(
        proxy_type: &ProxyType,
        call: &RuntimeCall,
    ) -> Option<CallDescription<AccountId, AssetKind>> {
        match (proxy_type, call) {
            (
                ProxyType::Limited,
                RuntimeCall::Balances(pallet_balances::Call::transfer_keep_alive { dest, .. }),
            ) => Some(CallDescription { spends: vec![AssetKind::Native], recipients: vec![*dest] }),
            (
                ProxyType::Limited,
                RuntimeCall::Assets(pallet_assets::Call::transfer_keep_alive {
                    id, target, ..
                }),
            ) => Some(CallDescription {
                spends: vec![AssetKind::WithId(*id)],
                recipients: vec![*target],
            }),
            _ => None,
        }
    }
}

parameter_types! {
    pub const LimitedProxy: ProxyType = ProxyType::Limited;
    pub const DepositHoldReason: RuntimeHoldReason =
        RuntimeHoldReason::ProxyLimits(pallet_proxy_limits::HoldReason::Deposit);
}

impl pallet_proxy_limits::Config for Test {
    type AssetKind = AssetKind;
    type Assets = UnionOf<Balances, Assets, NativeFromLeft, AssetKind, AccountId>;
    type Consideration = HoldConsideration<
        AccountId,
        Balances,
        DepositHoldReason,
        LinearStoragePrice<ConstU64<1>, ConstU64<1>, Balance>,
    >;
    type SpendLimitedTypes = Equals<LimitedProxy>;
    type CallDescriptions = TestCallDescriptions;
    type MaxAssets = ConstU32<4>;
    type MaxRecipients = ConstU32<4>;
}

pub fn new_test_ext() -> sp_io::TestExternalities {
    frame_system::GenesisConfig::<Test>::default().build_storage().unwrap().into()
}
