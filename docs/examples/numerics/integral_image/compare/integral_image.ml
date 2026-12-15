let build_integral_image pixels =
  let height = Array.length pixels in
  if height = 0 then invalid_arg "画像が空です";
  let width = Array.length pixels.(0) in
  if width = 0 || Array.exists (fun row -> Array.length row <> width) pixels then
    invalid_arg "画像は空でない長方形である必要があります";
  let sums = Array.make_matrix (height + 1) (width + 1) 0 in
  for y = 0 to height - 1 do
    let row_sum = ref 0 in
    for x = 0 to width - 1 do
      row_sum := !row_sum + pixels.(y).(x);
      sums.(y + 1).(x + 1) <- sums.(y).(x + 1) + !row_sum
    done
  done;
  sums

let rectangle_sum sums (x0, y0) (x1, y1) =
  if x0 < 0 || y0 < 0 || x1 < x0 || y1 < y0
     || x1 >= Array.length sums.(0) || y1 >= Array.length sums then None
  else Some (sums.(y1).(x1) - sums.(y0).(x1) - sums.(y1).(x0) + sums.(y0).(x0))

let () =
  let pixels = [| [|1; 2; 3; 4|]; [|5; 6; 7; 8|]; [|9; 10; 11; 12|] |] in
  let sums = build_integral_image pixels in
  List.iter
    (fun (label, top_left, bottom_right) ->
      match rectangle_sum sums top_left bottom_right with
      | Some value -> Printf.printf "%s = %d\n" label value
      | None -> Printf.printf "%s = 無効\n" label)
    [ ("画像全体", (0, 0), (4, 3));
      ("中央下の 2×2", (1, 1), (3, 3));
      ("左上の 2×2", (0, 0), (2, 2));
      ("空の範囲", (2, 1), (2, 3));
      ("画像外の範囲", (3, 0), (5, 2)) ]
