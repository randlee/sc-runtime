impl ReaderPool {
    #[doc = " Submits a synchronous compatibility read through the shared pool."]
    #[doc = ""]
    #[doc = " Older sealed storage contracts are synchronous, but their pure reads"]
    #[doc = " must still never borrow the serial writer connection. This path keeps"]
    #[doc = " the same bounded queue and deadline behavior as async agent reads."]
    pub(crate) fn submit_blocking<T, F>(
        &self,
        deadline: Duration,
        operation: F,
    ) -> Result<T, ReadLaneError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection, &SharedDbTarget) -> Result<T, ReadLaneError> + Send + 'static,
    {
        self.submit_blocking_with_class_at(deadline_at(deadline)?, deadline, None, operation)
    }
}
