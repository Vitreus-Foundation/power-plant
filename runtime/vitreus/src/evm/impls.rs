use crate::{
    opaque, AccountId, Babe, Balances, EnergyFee, NacManaging, Runtime, RuntimeCall, RuntimeOrigin,
    UncheckedExtrinsic,
};
use core::marker::PhantomData;
use frame_support::{
    pallet_prelude::{DispatchError, DispatchResult},
    traits::{
        fungible::{self, Inspect as _},
        tokens::{
            DepositConsequence, Fortitude, Precision, Preservation, Provenance, WithdrawConsequence,
        },
        Currency, ExistenceRequirement, FindAuthor, Imbalance, SignedImbalance, WithdrawReasons,
    },
    weights::Weight,
};
use pallet_energy_fee::{CallFee, CustomFee};
use pallet_evm::{AddressMapping, FeeCalculator};
use parity_scale_codec::{Decode, Encode};
use sp_core::{crypto::ByteArray, H160, U256};
use sp_runtime::{
    traits::{DispatchInfoOf, Dispatchable, PostDispatchInfoOf, Zero},
    transaction_validity::{InvalidTransaction, TransactionValidity, TransactionValidityError},
    ConsensusEngineId, Saturating,
};

pub struct FixedFeeCalculator;
impl FeeCalculator for FixedFeeCalculator {
    fn min_gas_price() -> (U256, Weight) {
        (U256::one(), Weight::zero())
    }
}

pub struct CurrencyAdapter<T>(PhantomData<T>);

impl<T> Currency<AccountId> for CurrencyAdapter<T>
where
    T: fungible::Inspect<AccountId> + fungible::Balanced<AccountId> + fungible::Mutate<AccountId>,
{
    type Balance = <T as fungible::Inspect<AccountId>>::Balance;
    type PositiveImbalance = fungible::Debt<AccountId, T>;
    type NegativeImbalance = fungible::Credit<AccountId, T>;

    fn total_balance(who: &AccountId) -> Self::Balance {
        T::total_balance(who)
    }

    fn can_slash(who: &AccountId, value: Self::Balance) -> bool {
        if value.is_zero() {
            return true;
        }
        Self::free_balance(who) >= value
    }

    fn total_issuance() -> Self::Balance {
        T::total_issuance()
    }

    fn minimum_balance() -> Self::Balance {
        T::minimum_balance()
    }

    fn burn(amount: Self::Balance) -> Self::PositiveImbalance {
        if amount.is_zero() {
            return Self::PositiveImbalance::zero();
        }
        T::rescind(amount)
    }

    fn issue(amount: Self::Balance) -> Self::NegativeImbalance {
        if amount.is_zero() {
            return Self::NegativeImbalance::zero();
        }
        T::issue(amount)
    }

    fn free_balance(who: &AccountId) -> Self::Balance {
        T::reducible_balance(who, Preservation::Preserve, Fortitude::Polite)
    }

    fn ensure_can_withdraw(
        who: &AccountId,
        amount: Self::Balance,
        _reasons: WithdrawReasons,
        _new_balance: Self::Balance,
    ) -> DispatchResult {
        if amount.is_zero() {
            return Ok(());
        }
        T::can_withdraw(who, amount).into_result(true).map(|_| ())
    }

    fn transfer(
        source: &AccountId,
        dest: &AccountId,
        value: Self::Balance,
        existence_requirement: ExistenceRequirement,
    ) -> DispatchResult {
        if value.is_zero() {
            return Ok(());
        }

        let preservation = match existence_requirement {
            ExistenceRequirement::KeepAlive => Preservation::Preserve,
            ExistenceRequirement::AllowDeath => Preservation::Expendable,
        };
        T::transfer(source, dest, value, preservation).map(|_| ())
    }

    fn slash(who: &AccountId, value: Self::Balance) -> (Self::NegativeImbalance, Self::Balance) {
        if value.is_zero() {
            return (Self::NegativeImbalance::zero(), Zero::zero());
        }

        let imbalance = T::withdraw(
            who,
            value,
            Precision::BestEffort,
            Preservation::Preserve,
            Fortitude::Force,
        )
        .unwrap_or_else(|_| Self::NegativeImbalance::zero());

        let remaining = value.saturating_sub(imbalance.peek());

        (imbalance, remaining)
    }

    fn deposit_into_existing(
        who: &AccountId,
        value: Self::Balance,
    ) -> Result<Self::PositiveImbalance, DispatchError> {
        if value.is_zero() {
            return Ok(Self::PositiveImbalance::zero());
        }
        T::deposit(who, value, Precision::Exact)
    }

    fn deposit_creating(who: &AccountId, value: Self::Balance) -> Self::PositiveImbalance {
        if value.is_zero() {
            return Self::PositiveImbalance::zero();
        }
        T::deposit(who, value, Precision::Exact).unwrap_or_else(|_| Self::PositiveImbalance::zero())
    }

    fn withdraw(
        who: &AccountId,
        value: Self::Balance,
        _reasons: WithdrawReasons,
        liveness: ExistenceRequirement,
    ) -> Result<Self::NegativeImbalance, DispatchError> {
        if value.is_zero() {
            return Ok(Self::NegativeImbalance::zero());
        }

        let preservation = match liveness {
            ExistenceRequirement::KeepAlive => Preservation::Preserve,
            ExistenceRequirement::AllowDeath => Preservation::Expendable,
        };
        T::withdraw(who, value, Precision::Exact, preservation, Fortitude::Polite)
    }

    fn make_free_balance_be(
        who: &AccountId,
        balance: Self::Balance,
    ) -> SignedImbalance<Self::Balance, Self::PositiveImbalance> {
        T::set_balance(who, balance);
        SignedImbalance::Positive(Self::PositiveImbalance::zero())
    }
}

impl<T: fungible::Inspect<AccountId>> fungible::Inspect<AccountId> for CurrencyAdapter<T> {
    type Balance = T::Balance;

    fn total_issuance() -> Self::Balance {
        T::total_issuance()
    }

    fn minimum_balance() -> Self::Balance {
        T::minimum_balance()
    }

    fn total_balance(who: &AccountId) -> Self::Balance {
        T::total_balance(who)
    }

    fn balance(who: &AccountId) -> Self::Balance {
        T::balance(who)
    }

    fn reducible_balance(
        who: &AccountId,
        preservation: Preservation,
        force: Fortitude,
    ) -> Self::Balance {
        T::reducible_balance(who, preservation, force)
    }

    fn can_deposit(
        who: &AccountId,
        amount: Self::Balance,
        provenance: Provenance,
    ) -> DepositConsequence {
        T::can_deposit(who, amount, provenance)
    }

    fn can_withdraw(who: &AccountId, amount: Self::Balance) -> WithdrawConsequence<Self::Balance> {
        T::can_withdraw(who, amount)
    }
}

pub struct FindAuthorTruncated<F>(PhantomData<F>);
impl<F: FindAuthor<u32>> FindAuthor<H160> for FindAuthorTruncated<F> {
    fn find_author<'a, I>(digests: I) -> Option<H160>
    where
        I: 'a + IntoIterator<Item = (ConsensusEngineId, &'a [u8])>,
    {
        if let Some(author_index) = F::find_author(digests) {
            let (public, _) = Babe::authorities()[author_index as usize].clone();
            return Some(H160::from_slice(&public.to_raw_vec()[4..24]));
        }
        None
    }
}

#[derive(Clone)]
pub struct TransactionConverter;

impl fp_rpc::ConvertTransaction<UncheckedExtrinsic> for TransactionConverter {
    fn convert_transaction(&self, transaction: pallet_ethereum::Transaction) -> UncheckedExtrinsic {
        UncheckedExtrinsic::new_bare(
            pallet_ethereum::Call::<Runtime>::transact { transaction }.into(),
        )
    }
}

impl fp_rpc::ConvertTransaction<opaque::UncheckedExtrinsic> for TransactionConverter {
    fn convert_transaction(
        &self,
        transaction: pallet_ethereum::Transaction,
    ) -> opaque::UncheckedExtrinsic {
        let extrinsic = UncheckedExtrinsic::new_bare(
            pallet_ethereum::Call::<Runtime>::transact { transaction }.into(),
        );
        let encoded = extrinsic.encode();
        opaque::UncheckedExtrinsic::decode(&mut &encoded[..])
            .expect("Encoded extrinsic is always valid")
    }
}

// NAC level required for an Ethereum transaction.
const CALL_ACCESS_LEVEL: u8 = 1;

// user doesn't have NAC to dispatch transaction
const ACCESS_RESTRICTED: u8 = u8::MAX;

impl fp_self_contained::SelfContainedCall for RuntimeCall {
    type SignedInfo = H160;

    fn is_self_contained(&self) -> bool {
        match self {
            RuntimeCall::Ethereum(call) => call.is_self_contained(),
            _ => false,
        }
    }

    fn check_self_contained(&self) -> Option<Result<Self::SignedInfo, TransactionValidityError>> {
        match self {
            RuntimeCall::Ethereum(call) => call.check_self_contained(),
            _ => None,
        }
    }

    fn validate_self_contained(
        &self,
        info: &Self::SignedInfo,
        dispatch_info: &DispatchInfoOf<RuntimeCall>,
        len: usize,
    ) -> Option<TransactionValidity> {
        match self {
            RuntimeCall::Ethereum(call) => {
                // The EVM runs Cancun, which has no EIP-7702, so the authorizations of such a
                // transaction would be ignored.
                if matches!(
                    call,
                    pallet_ethereum::Call::transact {
                        transaction: pallet_ethereum::Transaction::EIP7702(_)
                    }
                ) {
                    return Some(Err(InvalidTransaction::Call.into()));
                }

                let account_id =
                    <Runtime as pallet_evm::Config>::AddressMapping::into_account_id(*info);

                if let CallFee::EVM(amount) =
                    EnergyFee::dispatch_info_to_fee(self, Some(dispatch_info), None)
                {
                    let (_, fee_vtrs_amount) =
                        if let Some(parts) = EnergyFee::calculate_fee_parts(&account_id, amount) {
                            parts
                        } else {
                            return Some(Err(InvalidTransaction::Payment.into()));
                        };

                    let vtrs_balance = Balances::reducible_balance(
                        &account_id,
                        Preservation::Protect,
                        Fortitude::Polite,
                    );

                    if fee_vtrs_amount > vtrs_balance {
                        return Some(Err(InvalidTransaction::Payment.into()));
                    }
                }

                if !NacManaging::user_has_access(account_id, CALL_ACCESS_LEVEL) {
                    return Some(Err(InvalidTransaction::Custom(ACCESS_RESTRICTED).into()));
                };

                call.validate_self_contained(info, dispatch_info, len)
            },
            _ => None,
        }
    }

    fn pre_dispatch_self_contained(
        &self,
        info: &Self::SignedInfo,
        dispatch_info: &DispatchInfoOf<RuntimeCall>,
        len: usize,
    ) -> Option<Result<(), TransactionValidityError>> {
        match self {
            RuntimeCall::Ethereum(call) => {
                call.pre_dispatch_self_contained(info, dispatch_info, len)
            },
            _ => None,
        }
    }

    fn apply_self_contained(
        self,
        info: Self::SignedInfo,
    ) -> Option<sp_runtime::DispatchResultWithInfo<PostDispatchInfoOf<Self>>> {
        match self {
            call @ RuntimeCall::Ethereum(pallet_ethereum::Call::transact { .. }) => {
                Some(call.dispatch(RuntimeOrigin::from(
                    pallet_ethereum::RawOrigin::EthereumTransaction(info),
                )))
            },
            _ => None,
        }
    }
}
