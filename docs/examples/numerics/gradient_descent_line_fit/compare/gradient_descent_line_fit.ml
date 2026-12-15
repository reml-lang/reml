let mean_squared_error points (slope, intercept) =
  let sum = List.fold_left
    (fun sum (x, y) ->
      let error = slope *. x +. intercept -. y in
      sum +. error *. error)
    0.0 points
  in
  sum /. float_of_int (List.length points)

let fit_line points initial ~rate ~steps =
  match points with
  | [] -> None
  | _ ->
      let scale = 2.0 /. float_of_int (List.length points) in
      let rec loop (slope, intercept) remaining =
        if remaining <= 0 then (slope, intercept)
        else
          let slope_sum, intercept_sum = List.fold_left
            (fun (slope_sum, intercept_sum) (x, y) ->
              let error = slope *. x +. intercept -. y in
              (slope_sum +. error *. x, intercept_sum +. error))
            (0.0, 0.0) points
          in
          loop (slope -. rate *. scale *. slope_sum,
                intercept -. rate *. scale *. intercept_sum) (remaining - 1)
      in
      Some (loop initial steps)

let () =
  let points = [(0.0, 1.2); (1.0, 2.8); (2.0, 5.0); (3.0, 7.3); (4.0, 8.7)] in
  let initial = (0.0, 0.0) in
  match fit_line points initial ~rate:0.05 ~steps:500 with
  | None ->
      print_endline "データ点がありません";
      exit 1
  | Some ((slope, intercept) as line) ->
      Printf.printf "初期 MSE = %.4f\n" (mean_squared_error points initial);
      Printf.printf "y = %.4fx + %.4f\n" slope intercept;
      Printf.printf "最終 MSE = %.4f\n" (mean_squared_error points line)
