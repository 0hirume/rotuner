use miette::{Result, miette};

pub(super) struct Reader<'bytes>(pub(super) &'bytes [u8]);

impl Reader<'_> {
    pub(super) fn take<const LENGTH: usize>(&mut self) -> Result<[u8; LENGTH]> {
        let (head, tail) = self
            .0
            .split_first_chunk()
            .ok_or_else(|| miette!("The document is truncated"))?;

        self.0 = tail;

        Ok(*head)
    }

    pub(super) fn integer(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.take()?))
    }

    pub(super) fn rectangle(&mut self) -> Result<[i32; 4]> {
        Ok([
            self.integer()?,
            self.integer()?,
            self.integer()?,
            self.integer()?,
        ])
    }
}
