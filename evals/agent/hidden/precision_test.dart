import 'package:flutter_test/flutter_test.dart';
import '_helpers.dart';

void main() {
  testWidgets('1 / 3 shows at most 10 decimals', (t) async {
    expect(await press(t, ['btn_1', 'btn_divide', 'btn_3', 'btn_equals']), '0.3333333333');
  });
  testWidgets('2 / 4 has no trailing zeros', (t) async {
    expect(await press(t, ['btn_2', 'btn_divide', 'btn_4', 'btn_equals']), '0.5');
  });
  testWidgets('whole results stay whole', (t) async {
    expect(await press(t, ['btn_1', 'btn_0', 'btn_divide', 'btn_2', 'btn_equals']), '5');
  });
}
