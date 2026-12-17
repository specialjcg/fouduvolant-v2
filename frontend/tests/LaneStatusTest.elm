module LaneStatusTest exposing (suite)

import Expect
import Test exposing (Test, describe, test)
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import View.Board exposing (laneStatus, restNote)


suite : Test
suite =
    describe "court status badge"
        [ test "a court with a match on it is playing" <|
            \_ ->
                laneStatus { playing = True, hasQueue = True, nextNeedsRest = True }
                    |> Expect.equal ( "badge live", "En cours" )
        , test "a free court whose next match waits for rested teams says so" <|
            \_ ->
                laneStatus { playing = False, hasQueue = True, nextNeedsRest = True }
                    |> Expect.equal ( "badge rest", "Repos" )
        , test "a free court with a match ready is free" <|
            \_ ->
                laneStatus { playing = False, hasQueue = True, nextNeedsRest = False }
                    |> Expect.equal ( "badge free", "Libre" )
        , test "a court with nothing left is idle" <|
            \_ ->
                laneStatus { playing = False, hasQueue = False, nextNeedsRest = False }
                    |> Expect.equal ( "badge idle", "Inactif" )
        , test "the rest note tells the organiser the match can still be started" <|
            \_ ->
                restNote
                    |> Query.fromHtml
                    |> Query.has [ Selector.containing [ Selector.text "Démarrer" ] ]
        ]
