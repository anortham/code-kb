abstract class Base {
  int first();
  int second();
  int third();
}

class Worker extends Base {
  @override
  int first() => 1;

  @override
  int second() => 2;

  @override
  int third() => 3;
}
