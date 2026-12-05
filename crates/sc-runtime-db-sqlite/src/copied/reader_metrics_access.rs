impl SharedDb {
    pub(crate) fn reader_lane_metrics(&self) -> ReaderLanesMetricsSnapshot {
        ReaderLanesMetricsSnapshot::from_lanes([self.read_pool.metrics()])
    }
}
