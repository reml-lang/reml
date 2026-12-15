let dot (a0, a1) (b0, b1) = Int64.(add (mul a0 b0) (mul a1 b1))

let multiply (row0, row1) ((b00, b01), (b10, b11)) =
  let col0 = (b00, b10) in
  let col1 = (b01, b11) in
  ((dot row0 col0, dot row0 col1), (dot row1 col0, dot row1 col1))

let matrix_power factor exponent =
  let rec loop product factor remaining =
    if remaining = 0 then product
    else
      let product =
        if remaining land 1 = 0 then product else multiply product factor
      in
      let next = remaining lsr 1 in
      if next = 0 then product else loop product (multiply factor factor) next
  in
  loop ((1L, 0L), (0L, 1L)) factor exponent

let fibonacci n =
  if n < 0 || n > 92 then None
  else if n = 0 then Some 0L
  else
    let ((value, _), _) = matrix_power ((1L, 1L), (1L, 0L)) (n - 1) in
    Some value

let show n =
  match fibonacci n with
  | Some value -> Printf.printf "F(%d) = %Ld\n" n value
  | None -> Printf.printf "F(%d) は int の計算範囲外です\n" n

let () = List.iter show [0; 1; 2; 10; 20; 50; 92; 93]
