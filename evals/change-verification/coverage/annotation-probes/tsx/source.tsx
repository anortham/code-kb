const registered = <T extends new (...args: any[]) => object>(target: T): T => target;

@registered
class First {}

@registered
class Second {}

@registered
class Third {}
