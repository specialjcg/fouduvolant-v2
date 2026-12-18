module EnterSubmitsTest exposing (suite)

import Html exposing (Html)
import Html.Attributes
import Test exposing (Test, describe, test)
import Test.Html.Event as Event
import Test.Html.Query as Query
import Test.Html.Selector as Selector
import Types exposing (Msg(..))
import View.List exposing (newTournamentForm)
import View.Pools exposing (courtsForm)
import View.ScoreForm exposing (scoreForm)
import View.Teams exposing (editRow, newTeamForm)


pressEnterIn : Html Msg -> Event.Event Msg
pressEnterIn html =
    html
        |> Query.fromHtml
        |> Event.simulate Event.submit


suite : Test
suite =
    describe "Enter submits the form being typed in"
        [ test "a live score" <|
            \_ ->
                scoreForm { matchId = "m-1", scores = ( "21", "15" ), submit = SubmitScore "m-1", cancel = Nothing, layout = "row" }
                    |> pressEnterIn
                    |> Event.expect (SubmitScore "m-1")
        , test "a score correction" <|
            \_ ->
                scoreForm { matchId = "m-1", scores = ( "21", "15" ), submit = Rescore "m-1", cancel = Just CancelEdit, layout = "row" }
                    |> pressEnterIn
                    |> Event.expect (Rescore "m-1")
        , test "the cancel button of a correction never submits it" <|
            \_ ->
                scoreForm { matchId = "m-1", scores = ( "21", "15" ), submit = Rescore "m-1", cancel = Just CancelEdit, layout = "row" }
                    |> Query.fromHtml
                    |> Query.find [ Selector.tag "button", Selector.containing [ Selector.text "✕" ] ]
                    |> Query.has [ Selector.attribute (Html.Attributes.type_ "button") ]
        , test "a new tournament" <|
            \_ ->
                newTournamentForm "Coupe"
                    |> pressEnterIn
                    |> Event.expect CreateTournament
        , test "a new team" <|
            \_ ->
                newTeamForm { name = "Les Rapaces", player1 = "Ana", player2 = "Bo", pool = "" } []
                    |> pressEnterIn
                    |> Event.expect AddTeam
        , test "a team edit" <|
            \_ ->
                editRow { id = "t-1", name = "Les Rapaces", player1 = "Ana", player2 = "Bo" }
                    |> pressEnterIn
                    |> Event.expect SaveTeamEdit
        , test "the number of courts" <|
            \_ ->
                courtsForm "3"
                    |> pressEnterIn
                    |> Event.expect SaveCourts
        ]
