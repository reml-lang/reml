let show label (value : Complex.t) =
  let sign = if value.im < 0. then '-' else '+' in
  Printf.printf "%s = %g %c %gi\n" label value.re sign (abs_float value.im)

let divide z (w : Complex.t) =
  if w.re = 0. && w.im = 0. then None else Some (Complex.div z w)

let show_quotient label z w =
  match divide z w with
  | Some value -> show label value
  | None -> Printf.printf "%s は未定義です\n" label

let () =
  let open Complex in
  let z = { re = 3.; im = 4. } in
  let w = { re = 1.; im = -2. } in
  show "z" z;
  show "w" w;
  show "z + w" (add z w);
  show "z - w" (sub z w);
  show "z * w" (mul z w);
  show_quotient "z / w" z w;
  show "conj(z)" (conj z);
  Printf.printf "|z|^2 = %g\n" (norm2 z);
  show_quotient "z / 0" z zero
