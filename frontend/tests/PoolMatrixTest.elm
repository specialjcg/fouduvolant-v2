module PoolMatrixTest exposing (suite)

import Dict
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import View.Pools exposing (poolMatrix)


suite : Test
suite =
    describe "pool cross table"
        [ test "column numbers sit centred above their centred scores" <|
            \_ ->
                poolMatrix (Dict.fromList [ ( "t1", "Aigles" ), ( "t2", "Pies" ) ]) [] [ "t1", "t2" ]
                    |> Query.fromHtml
                    |> Query.findAll [ Selector.tag "th", Selector.containing [ Selector.text "1" ] ]
                    |> Query.first
                    |> Query.has [ Selector.style "text-align" "center" ]
        ]
