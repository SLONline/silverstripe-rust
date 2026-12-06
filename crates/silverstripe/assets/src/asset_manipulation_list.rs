//! `SilverStripe\Assets\AssetManipulationList` – the assets of a record grouped by the state they must
//! end in (public, protected, deleted); a public asset is never demoted and only assets in no other
//! state are deleted.

/// an asset tuple without variant: (Filename, Hash)
pub type Asset = (String, String);

/// The state an asset must end in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// `AssetManipulationList::STATE_PUBLIC`
    Public,
    /// `AssetManipulationList::STATE_PROTECTED`
    Protected,
    /// `AssetManipulationList::STATE_DELETED`
    Deleted,
}

/// `SilverStripe\Assets\AssetManipulationList`: the assets of a record by state.
#[derive(Default, Debug)]
pub struct AssetManipulationList {
    public: Vec<Asset>,
    protected: Vec<Asset>,
    deleted: Vec<Asset>,
}

fn remove(list: &mut Vec<Asset>, a: &Asset) {
    list.retain(|x| x != a);
}

impl AssetManipulationList {
    /// addAsset(): adds the asset in the state; false if it is already in it (or public, for protected / deleted).
    pub fn add_asset(&mut self, asset: Asset, state: State) -> bool {
        match state {
            State::Public => {
                remove(&mut self.protected, &asset);
                remove(&mut self.deleted, &asset);
                if self.public.contains(&asset) {
                    return false;
                }
                self.public.push(asset);
            }
            State::Protected => {
                // Don't demote from public
                if self.public.contains(&asset) {
                    return false;
                }
                remove(&mut self.deleted, &asset);
                if self.protected.contains(&asset) {
                    return false;
                }
                self.protected.push(asset);
            }
            State::Deleted => {
                if self.public.contains(&asset) || self.protected.contains(&asset) || self.deleted.contains(&asset) {
                    return false;
                }
                self.deleted.push(asset);
            }
        }
        true
    }

    /// getPublicAssets()
    pub fn public_assets(&self) -> &[Asset] {
        &self.public
    }

    /// getProtectedAssets()
    pub fn protected_assets(&self) -> &[Asset] {
        &self.protected
    }

    /// getDeletedAssets()
    pub fn deleted_assets(&self) -> &[Asset] {
        &self.deleted
    }
}
