"""A made-up clock for core.py: time only passes when every thread waits, and one thread runs at a time, in a fixed order. So a talk of a minute plays in
a fraction of a second, and always in the same way."""
import collections, heapq, threading as real, time as real_time


class Over(BaseException):
    """The talk is over: whatever still waits ends here."""


class World:
    def __init__(self, start):
        self.now, self.start, self.n, self.dead = start, start, 0, False
        self.ready, self.later, self.all = collections.deque(), [], []
        self.me = self.new()

    def new(self):
        t = real.Semaphore(0)
        self.all.append(t)
        return t

    def next(self):
        """Lets the next one run. The caller has put itself on a list before."""
        while not self.ready:
            at, _, t, box = heapq.heappop(self.later)
            if box[0]:  # not woken by something else meanwhile
                box[0], self.now = False, max(self.now, at)
                self.ready.append(t)
        self.me = self.ready.popleft()
        self.me.release()

    def switch(self):
        me = self.me
        self.next()
        me.acquire()
        if self.dead:
            raise Over()

    def sleep(self, secs):
        if self.dead:
            raise Over()
        at = self.now + max(0, secs)
        while self.later and not self.later[0][3][0]:
            heapq.heappop(self.later)
        if not self.ready and (not self.later or self.later[0][0] > at):
            self.now = at
            return
        self.n += 1
        heapq.heappush(self.later, (at, self.n, self.me, [True]))
        self.switch()

    def block(self, waiters, timeout):
        """Waits on a list until somebody wakes it, or until then."""
        if self.dead:
            raise Over()
        box = [True]
        waiters.append((self.me, box))
        if timeout is not None:
            self.n += 1
            heapq.heappush(self.later, (self.now + max(0, timeout), self.n, self.me, box))
        self.switch()

    def wake(self, waiters):
        for t, box in waiters:
            if box[0]:
                box[0] = False
                self.ready.append(t)
        waiters.clear()

    def end(self):
        self.dead = True
        for t in self.all:
            t.release(1000)


W = None


def begin(start):
    global W
    W = World(start)
    return W


class Time:
    """In the place of the module `time`."""
    mktime = staticmethod(real_time.mktime)
    time = monotonic = perf_counter = staticmethod(lambda: W.now)
    sleep = staticmethod(lambda secs: W.sleep(secs))
    localtime = staticmethod(lambda at=None: real_time.localtime(W.now if at is None else at))
    strftime = staticmethod(lambda form, t=None: real_time.strftime(form, t or real_time.localtime(W.now)))


class Event:
    def __init__(self): self.on, self.waiters = False, []
    def is_set(self): return self.on
    def clear(self): self.on = False

    def set(self):
        self.on = True
        W.wake(self.waiters)

    def wait(self, timeout=None):
        end = None if timeout is None else W.now + timeout
        while not self.on and (end is None or W.now < end):
            W.block(self.waiters, None if end is None else end - W.now)
        return self.on


class Lock:
    def __init__(self): self.owner, self.deep, self.waiters = None, 0, []

    def acquire(self, blocking=True, timeout=-1):
        while self.deep:
            if not blocking:
                return False
            W.block(self.waiters, None)
        self.owner, self.deep = W.me, 1
        return True

    def release(self):
        self.deep -= 1
        if not self.deep:
            self.owner = None
            W.wake(self.waiters)

    def locked(self): return bool(self.deep)
    def __enter__(self): self.acquire()
    def __exit__(self, *a): self.release()


class RLock(Lock):
    def acquire(self, blocking=True, timeout=-1):
        if self.deep and self.owner is W.me:
            self.deep += 1
            return True
        return super().acquire(blocking)


class Thread:
    def __init__(self, target=None, args=(), kwargs=None, daemon=None, name=None):
        self.what, self.args, self.kwargs, self.done = target, args, kwargs or {}, Event()

    def start(self):
        w, me = W, W.new()

        def run():
            me.acquire()
            try:
                if not w.dead:
                    self.what(*self.args, **self.kwargs)
            except Over:
                return
            except Exception:
                import traceback
                traceback.print_exc()
            if w.dead:
                return
            self.done.set()
            w.next()
        real.Thread(target=run, daemon=True).start()
        w.ready.append(me)

    def join(self, timeout=None): self.done.wait(timeout)
    def is_alive(self): return not self.done.on


class Timer(Thread):
    def __init__(self, secs, what):
        super().__init__(target=self.later)
        self.secs, self.then, self.off = secs, what, False

    def later(self):
        Time.sleep(self.secs)
        if not self.off:
            self.then()

    def cancel(self): self.off = True


class Threading:
    """In the place of the module `threading`."""
    Event, Lock, RLock, Thread, Timer = Event, Lock, RLock, Thread, Timer
