import 'package:flutter_test/flutter_test.dart';
import '_helpers.dart';

void main() {
  testWidgets('50 % is 0.5', (t) async {
    expect(await press(t, ['btn_5', 'btn_0', 'btn_percent']), '0.5');
  });
  testWidgets('200 % is 2', (t) async {
    expect(await press(t, ['btn_2', 'btn_0', 'btn_0', 'btn_percent']), '2');
  });
}
