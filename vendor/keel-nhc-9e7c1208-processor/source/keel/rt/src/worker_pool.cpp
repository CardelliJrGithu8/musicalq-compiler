#include <keel/rt/worker_pool.hpp>

#include <keel/base/clock.hpp>
#include <keel/rt/wake.hpp>

#include <algorithm>
#include <cstdio>

namespace keel::rt {

WorkerPool::WorkerPool(const base::NonRealtime& nrt) noexcept { static_cast<void>(nrt); }

WorkerPool::~WorkerPool() {
    if (running()) {
        const base::NonRealtime nrt;
        stop(nrt);
    }
}

base::Status WorkerPool::start(const base::NonRealtime& nrt, const Config& config) {
    if (running()) {
        return base::baseError(base::BaseError::Busy, "WorkerPool::start: already running");
    }
    config_ = config;
    config_.workers = std::clamp<std::uint32_t>(config.workers, 1, kMaxWorkers);
    config_.barrierNanos = std::min(config.barrierNanos != 0 ? config.barrierNanos : Config{}.barrierNanos, kMaxBarrierNanos);
    stopping_.store(false, std::memory_order_release);
    set_.store(nullptr, std::memory_order_release);
    outstanding_.store(0, std::memory_order_release);
    readyStatus_ = base::Status::success();
    for (std::uint32_t i = 0; i < config_.workers; ++i) {
        auto worker = std::make_unique<Worker>();
        worker->pool = this;
        worker->index = i + 1;
        worker->context = std::make_unique<RealtimeThreadContext>(nrt, config_.context);
        char name[32];
        const int n = std::snprintf(name, sizeof(name), "keel-worker-%u", i + 1);
        static_cast<void>(n);
        const base::Status started = worker->thread.start(nrt, name, &WorkerPool::entry, worker.get(), config_.priority);
        if (!started.ok()) {
            workers_.push_back(std::move(worker)); // joined by stop()
            stop(nrt);
            return started;
        }
        workers_.push_back(std::move(worker));
    }
    // The activation rule: every worker must hold realtime scheduling. A thread stores its
    // priority status before running its entry, and the entry raises `started` first, so the
    // status is final once every worker has started.
    bool allRealtime = config_.priority == base::ThreadPriority::Realtime;
    for (const std::unique_ptr<Worker>& w : workers_) {
        std::uint32_t waited = 0;
        while (!w->started.load(std::memory_order_acquire) && waited < 5000) {
            base::sleepMillis(nrt, 1);
            ++waited;
        }
        if (!w->thread.priorityStatus().ok()) {
            allRealtime = false;
            readyStatus_ = w->thread.priorityStatus();
        }
    }
    const bool ready = allRealtime || !config_.requireRealtime;
    if (!ready && readyStatus_.ok()) {
        readyStatus_ = base::baseError(base::BaseError::NotPrepared, "WorkerPool: the workers have no realtime scheduling");
    }
    ready_.store(ready, std::memory_order_release);
    return base::Status::success();
}

void WorkerPool::stop(const base::NonRealtime& nrt) noexcept {
    stopping_.store(true, std::memory_order_release);
    ready_.store(false, std::memory_order_release);
    epoch_.fetch_add(1, std::memory_order_acq_rel);
    wakeWorkers(epoch_);
    for (std::unique_ptr<Worker>& w : workers_) {
        if (w->thread.joinable()) {
            w->thread.join(nrt);
        }
    }
    workers_.clear();
    set_.store(nullptr, std::memory_order_release);
    outstanding_.store(0, std::memory_order_release); // every worker released its set before it joined
}

std::uint64_t WorkerPool::jobsRun(std::uint32_t worker) const noexcept {
    return worker < workers_.size() ? workers_[worker]->jobs.load(std::memory_order_relaxed) : 0;
}

bool WorkerPool::dispatch(TaskSet& set, Realtime& rt) noexcept {
    static_cast<void>(rt);
    if (!ready_.load(std::memory_order_acquire) || workers_.empty()) {
        return false;
    }
    // One set at a time: a worker that has not returned from the previous set (parked by the
    // scheduler before it entered run(), or still inside) keeps the pool from taking another, so
    // every worker sees every dispatch and every hold is matched by its release.
    if (outstanding_.load(std::memory_order_acquire) != 0) {
        return false;
    }
    const auto workers = static_cast<std::uint32_t>(workers_.size());
    set.hold(workers);
    outstanding_.store(workers, std::memory_order_release);
    set_.store(&set, std::memory_order_release);
    job_.store(set.job(), std::memory_order_release);
    epoch_.fetch_add(1, std::memory_order_acq_rel);
    wakes_.fetch_add(1, std::memory_order_relaxed);
    wakeWorkers(epoch_);
    return true;
}

void WorkerPool::entry(void* context) noexcept {
    auto* worker = static_cast<Worker*>(context);
    worker->pool->workerLoop(*worker);
}

void WorkerPool::workerLoop(Worker& worker) noexcept {
    worker.started.store(true, std::memory_order_release);
    std::uint64_t seen = epoch_.load(std::memory_order_acquire);
    for (;;) {
        // Spin briefly for the next block (back-to-back blocks avoid the kernel), then park.
        const std::uint64_t spinStart = base::monotonicNanos();
        const std::uint64_t spinNanos = static_cast<std::uint64_t>(config_.spinBeforeParkMicros) * 1000u;
        while (epoch_.load(std::memory_order_acquire) == seen) {
            spinPause();
            if (base::monotonicNanos() - spinStart > spinNanos) {
                parkOn(epoch_, seen);
            }
        }
        seen = epoch_.load(std::memory_order_acquire);
        if (stopping_.load(std::memory_order_acquire)) {
            return;
        }
        TaskSet* set = set_.load(std::memory_order_acquire);
        const std::uint64_t job = job_.load(std::memory_order_acquire);
        if (set == nullptr) {
            continue;
        }
        // The worker reports back to the pool first (it may take another set: the executor waits for
        // the set alone, and a dispatch right after that wait must not find the pool still counting
        // this worker), then releases the set, its last touch: the set may go once every worker has
        // released it. Both happen before the scope's teardown, which the audio thread need not
        // wait for.
        const bool proceed = config_.beforeRun == nullptr || config_.beforeRun(config_.beforeRunContext, *set, worker.index);
        if (proceed) {
            RealtimeScope scope(*worker.context);
            static_cast<void>(set->run(worker.index, scope.token(), base::monotonicNanos() + config_.barrierNanos, job)); // bounded: a starved claimer must not hold the pool
            worker.jobs.fetch_add(1, std::memory_order_release);
            outstanding_.fetch_sub(1, std::memory_order_acq_rel);
            set->release();
        } else {
            outstanding_.fetch_sub(1, std::memory_order_acq_rel);
            set->release();
        }
    }
}

} // namespace keel::rt
