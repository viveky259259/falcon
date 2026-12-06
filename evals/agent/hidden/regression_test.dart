import 'package:flutter_test/flutter_test.dart';
import '_helpers.dart';

void main() {
  testWidgets('12 + 3 = 15', (t) async {
    expect(await press(t, ['btn_1', 'btn_2', 'btn_plus', 'btn_3', 'btn_equals']), '15');
  });
  testWidgets('7 / 0 shows Error', (t) async {
    expect(await press(t, ['btn_7', 'btn_divide', 'btn_0', 'btn_equals']), 'Error');
  });
  testWidgets('2.5 x 4 = 10', (t) async {
    expect(await press(t, ['btn_2', 'btn_dot', 'btn_5', 'btn_multiply', 'btn_4', 'btn_equals']), '10');
  });
  testWidgets('C resets to 0', (t) async {
    expect(await press(t, ['btn_9', 'btn_clear']), '0');
  });
}
