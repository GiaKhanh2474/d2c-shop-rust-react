//! Shipping address book (FR-032).

use std::sync::Arc;

use uuid::Uuid;

use crate::domain::error::{AppError, AppResult};
use crate::domain::order::{Address, AddressInput};
use crate::domain::ports::AddressRepository;
use crate::domain::user::{Actor, Role};

pub const MAX_ADDRESSES: usize = 20;

pub struct AddressService {
    repo: Arc<dyn AddressRepository>,
}

impl AddressService {
    pub fn new(repo: Arc<dyn AddressRepository>) -> Self {
        Self { repo }
    }

    pub async fn list(&self, actor: &Actor) -> AppResult<Vec<Address>> {
        actor.require(&[Role::Buyer])?;
        self.repo.list(actor.id).await
    }

    pub async fn create(&self, actor: &Actor, input: AddressInput) -> AppResult<Address> {
        actor.require(&[Role::Buyer])?;
        let input = input.normalize()?;
        if self.repo.list(actor.id).await?.len() >= MAX_ADDRESSES {
            return Err(AppError::validation("You can save at most 20 addresses"));
        }
        self.repo.create(actor.id, &input).await
    }

    pub async fn update(&self, actor: &Actor, id: Uuid, input: AddressInput) -> AppResult<Address> {
        actor.require(&[Role::Buyer])?;
        let input = input.normalize()?;
        self.repo.update(actor.id, id, &input).await?.ok_or_else(|| AppError::not_found("address"))
    }

    pub async fn delete(&self, actor: &Actor, id: Uuid) -> AppResult<()> {
        actor.require(&[Role::Buyer])?;
        if self.repo.delete(actor.id, id).await? {
            Ok(())
        } else {
            Err(AppError::not_found("address"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::testing::{actor, address_input, MemAddresses};

    #[tokio::test]
    async fn crud_is_scoped_to_owner() {
        let service = AddressService::new(Arc::new(MemAddresses::default()));
        let buyer = actor(Role::Buyer);
        let other = actor(Role::Buyer);
        let created = service.create(&buyer, address_input()).await.unwrap();
        assert_eq!(service.list(&buyer).await.unwrap().len(), 1);
        assert!(service.list(&other).await.unwrap().is_empty());
        assert!(matches!(service.update(&other, created.id, address_input()).await, Err(AppError::NotFound(_))));
        assert!(service.update(&buyer, created.id, address_input()).await.is_ok());
        assert!(matches!(service.delete(&other, created.id).await, Err(AppError::NotFound(_))));
        service.delete(&buyer, created.id).await.unwrap();
        assert!(matches!(service.list(&actor(Role::Admin)).await, Err(AppError::Forbidden(_))));
    }

    #[tokio::test]
    async fn enforces_limit_and_validation() {
        let service = AddressService::new(Arc::new(MemAddresses::default()));
        let buyer = actor(Role::Buyer);
        for _ in 0..MAX_ADDRESSES {
            service.create(&buyer, address_input()).await.unwrap();
        }
        assert!(service.create(&buyer, address_input()).await.is_err());
        let mut bad = address_input();
        bad.phone = "123".into();
        assert!(service.create(&actor(Role::Buyer), bad).await.is_err());
    }
}
