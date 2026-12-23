//! Configures `pallet_identity`, whose records have the fields of the People chains.

use crate::{
    deposit, AccountId, Balance, Balances, CouncilCollective, Runtime, RuntimeEvent, Signature,
    Treasury, DAYS, UNITS,
};
use enumflags2::{bitflags, BitFlags};
use frame_support::{
    parameter_types,
    traits::{ConstU32, EitherOfDiverse},
};
use frame_system::EnsureRoot;
use pallet_identity::{Data, IdentityInformationProvider};
use parity_scale_codec::{Decode, DecodeWithMemTracking, Encode, MaxEncodedLen};
use scale_info::TypeInfo;
use sp_runtime::{traits::Verify, RuntimeDebug};

#[cfg(feature = "runtime-benchmarks")]
use fp_account::{EthereumSignature, EthereumSigner};

parameter_types! {
    pub const MaxUsernameLength: u32 = 32;

    // Much higher than the storage of the record costs. `kill_identity` sends the deposit to the
    // treasury, so fake records cost a lot in bulk.
    pub const BasicDeposit: Balance = 1_000 * UNITS;
    pub const ByteDeposit: Balance = deposit(0, 1);
    pub const UsernameDeposit: Balance = deposit(0, MaxUsernameLength::get());
    // A new entry in `SuperOf`, with the parent's 20-byte `AccountId` and a name of up to 33
    // bytes, and 20 more bytes in the parent's `SubsOf`.
    pub const SubAccountDeposit: Balance = deposit(1, 73);
}

impl pallet_identity::Config for Runtime {
    type RuntimeEvent = RuntimeEvent;
    type Currency = Balances;
    type BasicDeposit = BasicDeposit;
    type ByteDeposit = ByteDeposit;
    type UsernameDeposit = UsernameDeposit;
    type SubAccountDeposit = SubAccountDeposit;
    type MaxSubAccounts = ConstU32<100>;
    type IdentityInformation = IdentityInfo;
    type MaxRegistrars = ConstU32<20>;
    type Slashed = Treasury;
    type ForceOrigin = EitherOfDiverse<
        EnsureRoot<AccountId>,
        pallet_collective::EnsureProportionAtLeast<AccountId, CouncilCollective, 3, 5>,
    >;
    type RegistrarOrigin = EnsureRoot<AccountId>;
    type OffchainSignature = Signature;
    type SigningPublicKey = <Signature as Verify>::Signer;
    type UsernameAuthorityOrigin = EnsureRoot<AccountId>;
    type PendingUsernameExpiration = ConstU32<{ 7 * DAYS }>;
    type UsernameGracePeriod = ConstU32<{ 3 * DAYS }>;
    type MaxSuffixLength = ConstU32<7>;
    type MaxUsernameLength = MaxUsernameLength;
    #[cfg(feature = "runtime-benchmarks")]
    type BenchmarkHelper = IdentityBenchmarkHelper;
    type WeightInfo = pallet_identity::weights::SubstrateWeight<Runtime>;
}

/// A field of [`IdentityInfo`], as a bit of the `fields` that a registrar sets with `set_fields`.
// The chain keeps those `fields` as a plain `u64`, so apps read its bits as the People chains
// number them. The bits follow the order of the variants, so reordering them breaks that numbering.
#[bitflags]
#[repr(u64)]
#[derive(Clone, Copy, PartialEq, Eq, RuntimeDebug)]
pub enum IdentityField {
    Display,
    Legal,
    Web,
    Matrix,
    Email,
    PgpFingerprint,
    Image,
    Twitter,
    GitHub,
    Discord,
}

/// The fields of an identity record, the same as on the People chains.
///
/// Text fields hold up to 32 bytes of UTF-8.
// Changing the fields, their order or their types needs a migration of `IdentityOf`, and clients
// that know the People record stop reading ours.
#[derive(
    Clone,
    Decode,
    DecodeWithMemTracking,
    Default,
    Encode,
    Eq,
    MaxEncodedLen,
    PartialEq,
    RuntimeDebug,
    TypeInfo,
)]
pub struct IdentityInfo {
    /// The name that wallets and explorers show for the account.
    pub display: Data,
    /// The legal name of the person or entity behind the account.
    pub legal: Data,
    /// A website, such as `https://example.com`.
    pub web: Data,
    /// A Matrix user ID, such as `@alice:matrix.org`.
    pub matrix: Data,
    /// An email address, such as `alice@example.com`.
    pub email: Data,
    /// The 20-byte fingerprint of a version 4 PGP key.
    pub pgp_fingerprint: Option<[u8; 20]>,
    /// A link to a logo or a photo, such as `https://example.com/logo.png`.
    pub image: Data,
    /// A Twitter/X username, such as `@alice`.
    pub twitter: Data,
    /// A GitHub username, such as `alice`.
    pub github: Data,
    /// A Discord username, such as `alice`.
    pub discord: Data,
}

impl IdentityInfo {
    fn fields(&self) -> BitFlags<IdentityField> {
        let Self {
            display,
            legal,
            web,
            matrix,
            email,
            pgp_fingerprint,
            image,
            twitter,
            github,
            discord,
        } = self;

        [
            (IdentityField::Display, display),
            (IdentityField::Legal, legal),
            (IdentityField::Web, web),
            (IdentityField::Matrix, matrix),
            (IdentityField::Email, email),
            (IdentityField::Image, image),
            (IdentityField::Twitter, twitter),
            (IdentityField::GitHub, github),
            (IdentityField::Discord, discord),
        ]
        .into_iter()
        .filter_map(|(field, data)| (!data.is_none()).then_some(field))
        .chain(pgp_fingerprint.map(|_| IdentityField::PgpFingerprint))
        .collect()
    }
}

impl IdentityInformationProvider for IdentityInfo {
    type FieldsIdentifier = u64;

    fn has_identity(&self, fields: Self::FieldsIdentifier) -> bool {
        BitFlags::<IdentityField>::from_bits(fields)
            .is_ok_and(|wanted| self.fields().contains(wanted))
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn create_identity_info() -> Self {
        // The largest record: every text field at the 32 bytes `Data::Raw` holds.
        let text = Data::Raw(alloc::vec![0; 32].try_into().expect("32 bytes fit into `Data::Raw`"));
        Self {
            display: text.clone(),
            legal: text.clone(),
            web: text.clone(),
            matrix: text.clone(),
            email: text.clone(),
            pgp_fingerprint: Some([0; 20]),
            image: text.clone(),
            twitter: text.clone(),
            github: text.clone(),
            discord: text,
        }
    }

    #[cfg(feature = "runtime-benchmarks")]
    fn all_fields() -> Self::FieldsIdentifier {
        BitFlags::<IdentityField>::all().bits()
    }
}

/// Signs usernames with an Ethereum key for the benchmarks of `pallet_identity`.
#[cfg(feature = "runtime-benchmarks")]
pub struct IdentityBenchmarkHelper;

#[cfg(feature = "runtime-benchmarks")]
impl pallet_identity::BenchmarkHelper<EthereumSigner, EthereumSignature>
    for IdentityBenchmarkHelper
{
    fn sign_message(message: &[u8]) -> (EthereumSigner, EthereumSignature) {
        let public = sp_io::crypto::ecdsa_generate(0.into(), None);
        // `EthereumSignature` checks the Keccak-256 hash of the message, and `ecdsa_sign` would
        // hash it with BLAKE2.
        let hash = sp_io::hashing::keccak_256(message);
        let signature = sp_io::crypto::ecdsa_sign_prehashed(0.into(), &public, &hash)
            .expect("the keystore holds the key it has just generated");
        (public.into(), EthereumSignature::new(signature))
    }
}
