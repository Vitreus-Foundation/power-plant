// SPDX-License-Identifier: Apache-2.0
// SPDX-FileCopyrightText: Alexander Pastushenka

use alloc::vec::Vec;
use frame_support::pallet_prelude::RuntimeDebug;

/// Describes what the calls made through spend-limited proxies do with assets.
///
/// The pallet uses it to reject a call that spends an asset the limit does not allow or sends
/// assets to an account that is not on the recipient list. Amounts are not described: the pallet
/// measures what actually left the owner's account. A runtime can build the call filter of a
/// spend-limited proxy type on top of it, so that the type allows exactly the calls it describes.
pub trait DescribeCall<ProxyType, Call, AccountId, AssetKind> {
    /// What `call` does with assets when a proxy of `proxy_type` makes it.
    ///
    /// `None` if a proxy of this type may not make such a call: the pallet then rejects it.
    fn describe(
        proxy_type: &ProxyType,
        call: &Call,
    ) -> Option<CallDescription<AccountId, AssetKind>>;
}

/// What a call does with the assets of the account it is made for.
#[derive(Clone, Eq, PartialEq, RuntimeDebug)]
pub struct CallDescription<AccountId, AssetKind> {
    /// Assets the call may take from the owner of the proxy.
    pub spends: Vec<AssetKind>,
    /// Accounts the call sends assets to. The owner of the proxy is always allowed, so it may be
    /// listed or left out.
    pub recipients: Vec<AccountId>,
}
