use crate::{AccountId, Balance, Balances};
use frame_support::traits::{
    BalanceStatus, Currency, ExistenceRequirement, LockIdentifier, LockableCurrency,
    ReservableCurrency, SignedImbalance, WithdrawReasons,
};
use sp_runtime::{DispatchError, DispatchResult};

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
