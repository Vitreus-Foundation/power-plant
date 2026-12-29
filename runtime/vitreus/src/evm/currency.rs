use crate::AccountId;
use core::marker::PhantomData;
use frame_support::{
    pallet_prelude::{DispatchError, DispatchResult},
    traits::{
        fungible,
        tokens::{
            DepositConsequence, Fortitude, Precision, Preservation, Provenance, WithdrawConsequence,
        },
        Currency, ExistenceRequirement, Imbalance, SignedImbalance, WithdrawReasons,
    },
};
use sp_runtime::{traits::Zero, Saturating};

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
