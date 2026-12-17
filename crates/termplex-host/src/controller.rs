use crate::protocol::{ErrorKind, HostError, HostResult};

#[derive(Default)]
pub struct Controller {
    connection: Option<u64>,
    epoch: u64,
}

impl Controller {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn epoch(&self) -> u64 {
        self.epoch
    }

    pub(crate) fn owner(&self) -> Option<(u64, u64)> {
        self.connection.map(|connection| (connection, self.epoch))
    }

    pub fn claim(&mut self, connection: u64, requested: u64) -> HostResult<u64> {
        if requested == u64::MAX {
            return Err(HostError::new(
                ErrorKind::Invalid,
                "invalid controller epoch",
            ));
        }
        if requested <= self.epoch {
            return Err(HostError::new(
                ErrorKind::Replaced,
                "controller epoch is stale",
            ));
        }
        self.connection = Some(connection);
        self.epoch = requested;
        Ok(requested)
    }

    pub fn authorize(&self, connection: u64, epoch: u64) -> HostResult<()> {
        if self.connection != Some(connection) || self.epoch != epoch {
            return Err(HostError::new(
                ErrorKind::Replaced,
                "controller epoch is stale",
            ));
        }
        Ok(())
    }

    #[cfg(windows)]
    pub(crate) fn disconnect(&mut self, connection: u64) {
        if self.connection == Some(connection) {
            self.connection = None;
        }
    }
}
